//! Query cost: the fan-out reads carry their own complexity weight and an operation selects at
//! most `MAX_ROOT_FIELDS` top-level fields, so one POST can't alias hundreds of searches. Every
//! document the website sends (the generated `apps/web/src/lib/gql/graphql.ts`, paint studio
//! included) must still pass depth, complexity and the root-field cap. Nothing is executed: a
//! test extension stops each request after validation, so no database is needed.

use std::sync::{Arc, Mutex};

use async_graphql::extensions::{
    Extension, ExtensionContext, ExtensionFactory, NextExecute, NextValidation,
};
use async_graphql::{Request, Response, ServerError, ValidationResult, Value, Variables};
use cyex_tv_api::gql::{
    self, AnswerHeld, MAX_ANSWER, MAX_ANSWERS, MAX_ARGUMENTS, MAX_BRACKETS, MAX_NAME,
    MAX_QUERY_BYTES, MAX_ROOT_FIELDS, MAX_SELECTIONS, MAX_VALUES,
};

/// Records the validated cost and stops before anything resolves.
#[derive(Clone, Default)]
struct StopAfterValidation(Arc<Mutex<Option<(usize, usize)>>>);

impl ExtensionFactory for StopAfterValidation {
    fn create(&self) -> Arc<dyn Extension> {
        Arc::new(self.clone())
    }
}

#[async_trait::async_trait]
impl Extension for StopAfterValidation {
    async fn validation(
        &self,
        ctx: &ExtensionContext<'_>,
        next: NextValidation<'_>,
    ) -> Result<ValidationResult, Vec<ServerError>> {
        let result = next.run(ctx).await?;
        *self.0.lock().unwrap() = Some((result.complexity, result.depth));
        Ok(result)
    }

    async fn execute(
        &self,
        _ctx: &ExtensionContext<'_>,
        _operation_name: Option<&str>,
        _next: NextExecute<'_>,
    ) -> Response {
        Response::new(Value::Null)
    }
}

/// Validates `query` against the real schema and limits: the errors, and the cost when it passed.
async fn check(query: &str) -> (Vec<ServerError>, Option<(usize, usize)>) {
    // A list field's weight is read from its `ids`, so a document that takes them as a variable
    // is validated with one ID, as the website sends it.
    let mut variables = serde_json::json!({});
    if query.contains("$ids: [ID!]!") {
        variables = serde_json::json!({ "ids": ["1"] });
    }
    check_with(query, variables).await
}

/// [`check`] with these variables.
async fn check_with(
    query: &str,
    variables: serde_json::Value,
) -> (Vec<ServerError>, Option<(usize, usize)>) {
    let stop = StopAfterValidation::default();
    let schema = gql::builder().extension(stop.clone()).finish();
    let request = Request::new(query).variables(Variables::from_json(variables));
    let response = schema.execute(request).await;
    let cost = *stop.0.lock().unwrap();
    (response.errors, cost)
}

/// Every operation document in the generated website file: the text of each
/// `new TypedDocumentString(`…`)`, fragment-only documents left out.
fn website_documents() -> Vec<(String, String)> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/src/lib/gql/graphql.ts");
    let source = std::fs::read_to_string(path).expect("the website's generated graphql.ts");
    let mut docs = Vec::new();
    for (i, part) in source
        .split("new TypedDocumentString(`")
        .skip(1)
        .enumerate()
    {
        let body = &part[..part.find('`').expect("a closing backtick")];
        let head = body.trim_start();
        if head.starts_with("fragment") {
            continue;
        }
        let name = head
            .split(|c: char| c == '(' || c == '{' || c.is_whitespace())
            .nth(1)
            .filter(|n| !n.is_empty())
            .map_or_else(|| format!("document {i}"), str::to_owned);
        docs.push((name, body.to_owned()));
    }
    docs
}

#[tokio::test]
async fn every_website_document_passes_the_limits() {
    let docs = website_documents();
    assert!(
        docs.len() > 100,
        "expected the website's documents, found {}",
        docs.len()
    );
    assert!(
        docs.iter().any(|(name, _)| name == "StudioPaints"),
        "the paint studio's documents are generated into the same file"
    );
    let mut failed = Vec::new();
    let mut heaviest = (0, String::new());
    for (name, doc) in &docs {
        let (errors, cost) = check(doc).await;
        if !errors.is_empty() {
            failed.push(format!("{name}: {:?}", errors[0].message));
            continue;
        }
        let (complexity, _) = cost.expect("validated");
        if complexity > heaviest.0 {
            heaviest = (complexity, name.clone());
        }
    }
    assert!(
        failed.is_empty(),
        "refused website documents:\n{}",
        failed.join("\n")
    );
    println!(
        "{} website documents pass; the heaviest is {} at {}",
        docs.len(),
        heaviest.1,
        heaviest.0
    );
}

#[tokio::test]
async fn aliased_searches_are_refused() {
    let one = "s0: searchEmotes(query: \"a\") { total items { id name } }";
    let (errors, _) = check(&format!("{{ {one} }}")).await;
    assert!(errors.is_empty(), "one search passes: {errors:?}");

    let many: String = (0..30)
        .map(|i| format!("s{i}: searchEmotes(query: \"a\") {{ total items {{ id name }} }} "))
        .collect();
    let (errors, _) = check(&format!("{{ {many} }}")).await;
    assert!(
        errors
            .iter()
            .any(|e| e.message.to_lowercase().contains("complex")),
        "30 aliased searches are refused for complexity: {errors:?}"
    );
}

/// Reads that build whole sets or go through many rows weigh more than the fields they select.
#[tokio::test]
async fn set_reads_and_scans_carry_a_weight() {
    for (field, least) in [
        ("globalSet { id }", 10),
        ("personalSet(platform: TWITCH, id: \"1\") { id }", 10),
        ("setCapacityRange(id: \"1\") { max }", 10),
        ("setChanges(id: \"1\", since: 1) { version }", 50),
        ("emoteChannels(id: \"1\") { login }", 20),
        ("emoteChannelUses(id: \"1\") { alias }", 20),
        ("mySets { id }", 100),
    ] {
        let (errors, cost) = check(&format!("{{ {field} }}")).await;
        assert!(errors.is_empty(), "{field}: {errors:?}");
        let (complexity, _) = cost.unwrap();
        assert!(complexity > least, "{field} costs {complexity}");
    }
    // Lookups of many chatters cost more the more they name.
    for (field, rest) in [
        ("personalSets", "{ platformUserId }"),
        ("chatterEmoteSets", "{ eventHolders { platformUserId } }"),
    ] {
        let query = |chatters: usize| {
            let ids: String = (1..=chatters).map(|i| format!("\"{i}\" ")).collect();
            format!("{{ {field}(platform: TWITCH, userIds: [{ids}]) {rest} }}")
        };
        let (_, few) = check(&query(10)).await;
        let (_, many) = check(&query(100)).await;
        let (few, many) = (few.unwrap().0, many.unwrap().0);
        assert!(few > 10 && many > 100, "{field}: {few}, then {many}");
    }
    let many: String = (0..10).map(|i| format!("s{i}: mySets {{ id }} ")).collect();
    let (errors, _) = check(&format!("{{ {many} }}")).await;
    assert!(
        errors
            .iter()
            .any(|e| e.message.to_lowercase().contains("complex")),
        "ten times every set of yours is refused: {errors:?}"
    );
}

/// Every ID a request names is looked up before it runs, so there is a most of them.
#[tokio::test]
async fn a_request_names_at_most_2000_different_ids() {
    let ask = async |ids: Vec<String>| {
        let schema = gql::builder()
            .extension(StopAfterValidation::default())
            .finish();
        let variables = Variables::from_json(serde_json::json!({ "ids": ids }));
        schema
            .execute(Request::new("{ __typename }").variables(variables))
            .await
            .errors
    };
    let ids = |n: usize| (1..=n).map(|i| i.to_string()).collect::<Vec<_>>();
    assert!(ask(ids(2_000)).await.is_empty());
    let errors = ask(ids(2_001)).await;
    assert_eq!(
        code_of(&errors),
        Some(Value::from("too_many")),
        "{errors:?}"
    );
    // The same ones again are no more of them.
    let twice = [ids(2_000), ids(2_000)].concat();
    assert!(ask(twice).await.is_empty());
}

#[tokio::test]
async fn root_fields_are_capped() {
    let fields = |n: usize| -> String { (0..n).map(|i| format!("t{i}: __typename ")).collect() };
    let (errors, _) = check(&format!("{{ {} }}", fields(MAX_ROOT_FIELDS))).await;
    assert!(
        errors.is_empty(),
        "{MAX_ROOT_FIELDS} root fields pass: {errors:?}"
    );

    let (errors, _) = check(&format!("{{ {} }}", fields(MAX_ROOT_FIELDS + 1))).await;
    let code = errors
        .first()
        .and_then(|e| e.extensions.as_ref())
        .and_then(|x| x.get("code"))
        .cloned();
    assert_eq!(code, Some(Value::from("too_many_fields")), "{errors:?}");

    // Fragments count too.
    let doc = format!(
        "query {{ ...A ...A }} fragment A on Query {{ {} }}",
        fields(MAX_ROOT_FIELDS / 2 + 1)
    );
    let (errors, _) = check(&doc).await;
    assert!(
        errors.iter().any(|e| e.message.contains("too much")),
        "fields through fragments count: {errors:?}"
    );

    // Also at the end of a long chain, of named fragments and of inline ones.
    let chain: String = (0..20)
        .map(|i| format!("fragment c{i} on Query {{ ...c{} }} ", i + 1))
        .collect();
    for doc in [
        format!(
            "query {{ ...c0 }} {chain} fragment c20 on Query {{ {} }}",
            fields(MAX_ROOT_FIELDS + 1)
        ),
        format!(
            "query {{ {} {} {} }}",
            "... on Query { ".repeat(20),
            fields(MAX_ROOT_FIELDS + 1),
            "} ".repeat(20)
        ),
    ] {
        let (errors, _) = check(&doc).await;
        assert_eq!(
            code_of(&errors),
            Some(Value::from("too_many_fields")),
            "{errors:?}"
        );
    }
}

fn code_of(errors: &[ServerError]) -> Option<Value> {
    errors.first()?.extensions.as_ref()?.get("code").cloned()
}

/// Checks run on every document before validation, so a nested one must be refused at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn documents_are_measured_with_their_fragments_written_out() {
    let nested = |levels: usize, last: &str| -> String {
        (0..levels)
            .map(|i| {
                let next = format!("...f{} ", i + 1).repeat(10);
                format!("fragment f{i} on Query {{ {next} }} ")
            })
            .chain([format!("fragment f{levels} on Query {{ {last} }}")])
            .collect()
    };
    let refused = [
        format!("query {{ ...f0 }} {}", nested(20, "__typename")),
        // An unknown fragment at the end, one inside itself, and none of them used.
        format!("query {{ ...f0 }} {}", nested(20, "...gone")),
        "query { ...a } fragment a on Query { ...b } fragment b on Query { ...a }".to_owned(),
        format!("query {{ __typename }} {}", nested(20, "__typename")),
        // A long chain.
        format!(
            "query {{ ...c0 }} {} fragment c500 on Query {{ __typename }}",
            (0..500)
                .map(|i| format!("fragment c{i} on Query {{ ...c{} }} ", i + 1))
                .collect::<String>()
        ),
        format!("{{ {} }}", "a ".repeat(MAX_SELECTIONS + 1)),
    ];
    for doc in refused {
        let start: String = doc.chars().take(60).collect();
        let run = tokio::spawn(async move { check(&doc).await });
        let (errors, _) = tokio::time::timeout(std::time::Duration::from_secs(10), run)
            .await
            .unwrap_or_else(|_| panic!("too slow: {start}"))
            .unwrap();
        assert_eq!(
            code_of(&errors),
            Some(Value::from("too_many_fields")),
            "{start}: {errors:?}"
        );
    }
    let (errors, _) = check(&format!("query {{ ...f0 }} {}", nested(1, "__typename"))).await;
    assert!(errors.is_empty(), "a small one passes: {errors:?}");
}

#[tokio::test]
async fn a_query_text_longer_than_the_limit_is_refused() {
    let padded = |len: usize| format!("{{ __typename }}{}", " ".repeat(len - 14));
    let (errors, _) = check(&padded(MAX_QUERY_BYTES)).await;
    assert!(errors.is_empty(), "{errors:?}");
    let (errors, _) = check(&padded(MAX_QUERY_BYTES + 1)).await;
    assert_eq!(
        code_of(&errors),
        Some(Value::from("too_large")),
        "{errors:?}"
    );
}

fn too_deep(errors: &[ServerError]) -> bool {
    errors
        .iter()
        .any(|e| e.message == "Query is nested too deep.")
}

/// Refused before the parser sees it: it has no limit of its own for these.
#[tokio::test]
async fn lists_and_objects_in_arguments_nest_only_so_deep() {
    let list = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
    let object = |n: usize| format!("{}1{}", "{a:".repeat(n), "}".repeat(n));
    for levels in [MAX_BRACKETS, 2_000, 15_000] {
        for doc in [
            format!("{{ set(id: {}) {{ id }} }}", list(levels)),
            format!("{{ __typename @skip(if: {}) }}", list(levels)),
            format!("query($a: Int = {}) {{ __typename }}", list(levels)),
            format!("{{ set(id: {}) {{ id }} }}", object(levels.min(8_000))),
        ] {
            let (errors, _) = check(&doc).await;
            assert!(too_deep(&errors), "{levels}: {errors:?}");
        }
    }
    let (errors, _) = check(&format!("{{ set(id: {}) {{ id }} }}", list(20))).await;
    assert!(!errors.is_empty() && !too_deep(&errors), "{errors:?}");
}

/// Brackets in strings and comments aren't nesting, and don't end any either.
#[tokio::test]
async fn brackets_in_strings_and_comments_do_not_count() {
    let open = "[".repeat(MAX_BRACKETS * 2);
    for doc in [
        format!("{{ set(id: \"{open}\") {{ id }} }}"),
        format!("{{ set(id: \"\"\"{open} \\\"\"\" \"\"\") {{ id }} }}"),
        format!("{{ __typename #{open}\n }}"),
        format!("{{ set(id: \"\\\"{open}\") {{ id }} }}"),
    ] {
        let (errors, _) = check(&doc).await;
        assert!(errors.is_empty(), "{doc}: {errors:?}");
    }
    let nested = |level: &str| {
        let (n, close) = (MAX_BRACKETS, "]".repeat(MAX_BRACKETS));
        format!("{{ set(id: {}1{close}) {{ id }} }}", level.repeat(n))
    };
    for level in [
        "[ #]\n",
        "[ \"]\" ",
        "[ \"\\\"]\" ",
        "[ \"\"\"]\"\"\" ",
        "[ \"\"\"\\\"\"\"]\"\"\" ",
    ] {
        let (errors, _) = check(&nested(level)).await;
        assert!(too_deep(&errors), "{level}: {errors:?}");
    }
    // Three quotes that nothing closes: an empty string, and one that starts after it.
    let doc = format!(
        "{{ set(id: [\"\"\"a\" {}]) {{ id }} }}",
        "[".repeat(MAX_BRACKETS) + &"]".repeat(MAX_BRACKETS)
    );
    let (errors, _) = check(&doc).await;
    assert!(too_deep(&errors), "{errors:?}");
}

/// A variable is copied wherever it is used, so it counts at each place.
#[tokio::test]
async fn a_variable_counts_at_every_place_it_is_used() {
    let ids = |n: usize| serde_json::json!({ "v": vec!["1"; n] });
    let used = |times: usize| {
        let fields: String = (0..times)
            .map(|i| format!("a{i}: __typename @skip(if: $v) "))
            .collect();
        format!("query($v: [String!]) {{ {fields} }}")
    };
    let too_many = |errors: &[ServerError]| code_of(errors) == Some(Value::from("too_many_fields"));
    // The largest lookup, asked for twice in one request.
    let (errors, _) = check_with(&used(2), ids(2_000)).await;
    assert!(!too_many(&errors), "{errors:?}");
    let (errors, _) = check_with(&used(11), ids(2_000)).await;
    assert!(too_many(&errors), "{errors:?}");
    // Many times in one argument, a long text, a default in the query itself.
    let list = format!(
        "query($v: [String!]) {{ set(id: [{}]) {{ id }} }}",
        "$v ".repeat(40)
    );
    let (errors, _) = check_with(&list, ids(MAX_VALUES / 20)).await;
    assert!(too_many(&errors), "{errors:?}");
    let text = serde_json::json!({ "v": "x".repeat(200_000) });
    let (errors, _) = check_with(&list, text).await;
    assert!(too_many(&errors), "{errors:?}");
    let default = format!(
        "query($v: [Int] = [{}]) {{ __typename @skip(if: [{}]) }}",
        "0 ".repeat(5_000),
        "$v ".repeat(10)
    );
    let (errors, _) = check(&default).await;
    assert!(too_many(&errors), "{errors:?}");
}

#[tokio::test]
async fn a_name_has_at_most_100_characters() {
    let named = |n: usize| format!("{{ {}: __typename }}", "a".repeat(n));
    let (errors, _) = check(&named(MAX_NAME)).await;
    assert!(errors.is_empty(), "{errors:?}");
    let (errors, _) = check(&named(MAX_NAME + 1)).await;
    assert!(
        errors[0].message.contains("at most 100 characters"),
        "{errors:?}"
    );
}

/// Every fragment around two fields that don't go together finds them again, so fields count more
/// the deeper they lie in fragments.
#[tokio::test]
async fn fields_in_nested_fragments_count_for_each_of_them() {
    let nested = |levels: usize| {
        let (open, close) = ("... { ".repeat(levels), "} ".repeat(levels));
        format!("{{ {open} {} {close} }}", "a: __typename ".repeat(40))
    };
    let (errors, _) = check(&nested(2)).await;
    assert!(errors.is_empty(), "{errors:?}");
    let (errors, _) = check(&nested(10)).await;
    assert_eq!(
        code_of(&errors),
        Some(Value::from("too_many_fields")),
        "{errors:?}"
    );
}

#[tokio::test]
async fn a_field_takes_a_few_arguments_and_directives() {
    let arguments = |n: usize| -> String { (0..n).map(|i| format!("a{i}: 1 ")).collect() };
    for doc in [
        format!("{{ __typename({}) }}", arguments(MAX_ARGUMENTS + 1)),
        format!("{{ __typename @skip({}) }}", arguments(MAX_ARGUMENTS + 1)),
    ] {
        let (errors, _) = check(&doc).await;
        assert_eq!(
            code_of(&errors),
            Some(Value::from("too_many_fields")),
            "{errors:?}"
        );
    }
    let many = "@include(if: true) ".repeat(20);
    let (errors, _) = check(&format!("{{ __typename {many} }}")).await;
    assert!(!errors.is_empty(), "20 directives on a field are refused");
}

#[tokio::test]
async fn a_wrong_field_name_gets_no_suggestion() {
    let (errors, _) = check("{ searchEmote(query: \"a\") { total } }").await;
    let message = &errors.first().expect("an error").message;
    assert!(message.contains("searchEmote"), "{message}");
    assert!(!message.contains("Did you mean"), "{message}");
}

/// The answer's own size: the schema lists itself, so this needs no database.
#[tokio::test]
async fn an_answer_is_cut_at_the_largest_it_may_be() {
    let run = |fields: String| async move {
        let schema = gql::builder().finish();
        let doc = format!("{{ __schema {{ types {{ fields {{ {fields} }} }} }} }}");
        schema.execute(Request::new(doc)).await
    };
    let once = run("name".to_owned()).await;
    assert!(once.errors.is_empty(), "{:?}", once.errors);
    let listed: usize = once.data.into_json().unwrap()["__schema"]["types"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["fields"].as_array().map(Vec::len))
        .sum();
    let copies = MAX_ANSWER / listed + 2;

    for field in ["name", "__typename"] {
        let many: String = (0..copies).map(|i| format!("f{i}: {field} ")).collect();
        let answer = run(many).await;
        assert_eq!(
            code_of(&answer.errors),
            Some(Value::from("too_many_fields")),
            "{field}: {:?}",
            answer.errors
        );
        assert_eq!(answer.errors.len(), 1, "one error for the whole answer");
    }
    // Written as a fragment they count the same.
    let schema = gql::builder().finish();
    let many: String = (0..copies).map(|i| format!("f{i}: __typename ")).collect();
    let doc = format!(
        "{{ __schema {{ types {{ fields {{ ...F }} }} }} }} fragment F on __Field {{ {many} }}"
    );
    let answer = schema.execute(Request::new(doc)).await;
    assert_eq!(
        code_of(&answer.errors),
        Some(Value::from("too_many_fields"))
    );
}

/// A list of plain values counts them, and what an answer takes is given back when whoever sends
/// it lets go of it.
#[tokio::test]
async fn the_room_of_an_answer_is_its_own_until_it_is_sent() {
    let schema = gql::builder().finish();
    let run = async |doc: String| {
        let held = AnswerHeld::default();
        let answer = schema.execute(Request::new(doc).data(held.clone())).await;
        (answer, held)
    };
    let (answer, held) = run("{ __schema { directives { locations } } }".to_owned()).await;
    let directives = answer.data.into_json().unwrap()["__schema"]["directives"].clone();
    let directives = directives.as_array().unwrap();
    let locations: usize = directives
        .iter()
        .map(|d| d["locations"].as_array().unwrap().len())
        .sum();
    // The answer, the schema and each directive are objects of one field; then every location.
    assert_eq!(held.size(), 5 * (2 + directives.len()) + locations);
    drop(held);

    // Answers of about 200,000 each: the last ones wait until the first are sent.
    let (_, one) = run("{ __schema { types { fields { name } } } }".to_owned()).await;
    let copies = 200_000 / one.size() + 1;
    drop(one);
    let fields: String = (0..copies)
        .map(|i| format!("t{i}: types {{ fields {{ name }} }} "))
        .collect();
    let large = format!("{{ __schema {{ {fields} }} }}");
    let mut kept = Vec::new();
    let refused = loop {
        let (answer, held) = run(large.clone()).await;
        if !answer.errors.is_empty() {
            break answer.errors;
        }
        kept.push(held);
        assert!(kept.len() < 10, "never full");
    };
    assert_eq!(code_of(&refused), Some(Value::from("busy")), "{refused:?}");
    let together: usize = kept.iter().map(AnswerHeld::size).sum();
    assert!(together <= MAX_ANSWERS, "{together}");
    drop(kept);
    let (answer, _) = run(large.clone()).await;
    assert!(answer.errors.is_empty(), "{:?}", answer.errors);
    // Without anybody to hold it, as on the socket, nothing is kept at all.
    for _ in 0..10 {
        let answer = schema.execute(Request::new(large.clone())).await;
        assert!(answer.errors.is_empty(), "{:?}", answer.errors);
    }
}

/// Somebody else's answer is only in the way until it is sent.
#[tokio::test]
async fn a_large_answer_waits_for_room_instead_of_failing() {
    let schema = gql::builder().finish();
    let run = async |doc: &str| {
        let held = AnswerHeld::default();
        let answer = schema.execute(Request::new(doc).data(held.clone())).await;
        (answer, held)
    };
    let types = |copies: usize| {
        let fields: String = (0..copies)
            .map(|i| format!("t{i}: types {{ fields {{ name }} }} "))
            .collect();
        format!("{{ __schema {{ {fields} }} }}")
    };
    let (_, one) = run(&types(1)).await;
    let large = types(400_000 / one.size() + 1);
    drop(one);
    let (first, one) = run(&large).await;
    let (second, two) = run(&large).await;
    assert!(first.errors.is_empty() && second.errors.is_empty());
    let sent = async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        drop(one);
    };
    let ((third, _), ()) = tokio::join!(run(&large), sent);
    assert!(third.errors.is_empty(), "{:?}", third.errors);
    drop(two);
}

#[tokio::test]
async fn bodies_are_small_json() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;
    let app = axum::Router::new().route(
        "/",
        axum::routing::post(|body: axum::body::Bytes| async move { body.len().to_string() })
            .layer(axum::middleware::from_fn(gql::body_limit)),
    );
    let send = |kind: &str, size: usize| {
        let request = Request::post("/")
            .header("content-type", kind)
            .body(Body::from(vec![b' '; size]))
            .unwrap();
        let app = app.clone();
        async move { app.oneshot(request).await.unwrap().status().as_u16() }
    };
    assert_eq!(send("application/json", gql::MAX_BODY).await, 200);
    assert_eq!(send("application/json", gql::MAX_BODY + 1).await, 413);
    assert_eq!(send("Multipart/form-data; boundary=x", 10).await, 415);
}

#[tokio::test]
async fn aliased_gift_lists_are_refused() {
    let one =
        "g0: myReceivedGifts(limit: 50) { id kind state startsAt endsAt from { id displayName } }";
    let (errors, _) = check(&format!("{{ {one} }}")).await;
    assert!(errors.is_empty(), "one full list passes: {errors:?}");

    let many: String = (0..10)
        .map(|i| {
            format!(
                "r{i}: myReceivedGifts(limit: 50) {{ id kind state startsAt endsAt from {{ id displayName }} }} \
                 s{i}: mySentGifts(limit: 50) {{ id status recipient {{ id displayName }} }} "
            )
        })
        .collect();
    let (errors, _) = check(&format!("{{ {many} }}")).await;
    assert!(
        errors
            .iter()
            .any(|e| e.message.to_lowercase().contains("complex")),
        "10 aliased pairs of full gift lists are refused for complexity: {errors:?}"
    );
}

#[tokio::test]
async fn aliased_event_pages_with_gift_goals_are_refused() {
    let one = "e0: event(slug: \"x\") { slug giftGoals { giftsNeeded countsFrom countsUntil cosmetics { kind id name badge { id name } paint { id name } } } }";
    let (errors, _) = check(&format!("{{ {one} }}")).await;
    assert!(errors.is_empty(), "one event page passes: {errors:?}");

    let many: String = (0..MAX_ROOT_FIELDS)
        .map(|i| {
            format!(
                "e{i}: event(slug: \"x\") {{ slug giftGoals {{ giftsNeeded countsFrom countsUntil cosmetics {{ kind id name badge {{ id name }} paint {{ id name }} }} }} }} "
            )
        })
        .collect();
    let (errors, _) = check(&format!("{{ {many} }}")).await;
    assert!(
        errors
            .iter()
            .any(|e| e.message.to_lowercase().contains("complex")),
        "{MAX_ROOT_FIELDS} aliased event pages with goals are refused for complexity: {errors:?}"
    );

    // The staff list is one read of one event; the cosmetics inside are charged too.
    let staff = "g0: eventGiftGoals(eventId: \"x\") { id giftsNeeded reached items { kind id name badge { id } paint { id } } }";
    let (errors, cost) = check(&format!("{{ {staff} }}")).await;
    assert!(errors.is_empty(), "one staff list passes: {errors:?}");
    assert!(
        cost.is_some_and(|(c, _)| c >= 10),
        "the list is charged: {cost:?}"
    );
}

/// The schema's types as introspection lists them, by name: each field's name, its type with the
/// wrappers taken off, and whether it needs an argument.
async fn schema_types() -> std::collections::HashMap<String, Vec<(String, String, bool)>> {
    let schema = gql::builder().finish();
    let r = schema
        .execute(
            "{ __schema { types { name fields { name args { type { kind } }
               type { name ofType { name ofType { name ofType { name } } } } } } } }",
        )
        .await;
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let data = r.data.into_json().unwrap();
    let mut out = std::collections::HashMap::new();
    for t in data["__schema"]["types"].as_array().unwrap() {
        let Some(fields) = t["fields"].as_array() else {
            continue;
        };
        let fields = fields
            .iter()
            .map(|f| {
                let mut ty = &f["type"];
                while ty["name"].is_null() {
                    ty = &ty["ofType"];
                }
                let required = f["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|a| a["type"]["kind"] == "NON_NULL");
                (
                    f["name"].as_str().unwrap().to_owned(),
                    ty["name"].as_str().unwrap().to_owned(),
                    required,
                )
            })
            .collect();
        out.insert(t["name"].as_str().unwrap().to_owned(), fields);
    }
    out
}

/// Every field of `ty` the selection can take without arguments, objects opened `depth` more
/// levels (below that only their `__typename`).
fn select_all(
    types: &std::collections::HashMap<String, Vec<(String, String, bool)>>,
    ty: &str,
    depth: usize,
) -> String {
    let mut parts = Vec::new();
    for (name, field_ty, required) in &types[ty] {
        if *required {
            continue;
        }
        match types.get(field_ty) {
            None => parts.push(name.clone()),
            Some(_) if depth == 0 => parts.push(format!("{name} {{ __typename }}")),
            Some(_) => parts.push(format!(
                "{name} {{ {} }}",
                select_all(types, field_ty, depth - 1)
            )),
        }
    }
    parts.join(" ")
}

// ADR 0087: one `user` with every field (and every field of what those return, two levels down)
// passes the limits, but aliasing the heavy fields is refused like aliasing the old queries.
#[tokio::test]
async fn one_user_with_every_field_passes_the_limits() {
    let types = schema_types().await;
    assert!(types["User"].len() >= 40, "{:?}", types["User"]);
    let all = select_all(&types, "User", 2);
    for (field, _, _) in &types["User"] {
        assert!(all.contains(field.as_str()), "{field} isn't selected");
    }
    let query = format!("{{ user(id: \"1\") {{ {all} }} }}");
    let (errors, cost) = check(&query).await;
    assert!(errors.is_empty(), "{:?}", errors);
    let (complexity, depth) = cost.expect("validated");
    println!("every User field: complexity {complexity}, depth {depth}");
    // Through `me` and by connection too.
    let (errors, _) = check(&format!("{{ me {{ user {{ {all} }} }} }}")).await;
    assert!(errors.is_empty(), "{:?}", errors);
    let (errors, _) = check(&format!(
        "{{ userByConnection(platform: TWITCH, id: \"1\") {{ {all} }} }}"
    ))
    .await;
    assert!(errors.is_empty(), "{:?}", errors);
}

#[tokio::test]
async fn aliased_heavy_user_fields_are_refused() {
    let aliases: String = (0..6)
        .map(|i| {
            format!(
                "u{i}: user(id: \"{i}\") {{ activity {{ next }} listedSets {{ id }} emotes {{ total }} }} "
            )
        })
        .collect();
    let (errors, _) = check(&format!("{{ {aliases} }}")).await;
    assert!(
        errors.iter().any(|e| e.message.contains("complex")),
        "{errors:?}"
    );
    // One of them is fine.
    let (errors, _) =
        check("{ user(id: \"1\") { activity { next } listedSets { id } emotes { total } } }").await;
    assert!(errors.is_empty(), "{:?}", errors);
}

/// The introspection queries tools send: graphql-js `getIntrospectionQuery` with every option
/// (15 deep, what GraphiQL, Postman, Insomnia and codegen send) and with `typeDepth: 12` (18 deep).
const INTROSPECTION: [&str; 2] = [
    include_str!("fixtures/introspection-graphql-js.graphql"),
    include_str!("fixtures/introspection-deep.graphql"),
];

#[tokio::test]
async fn the_introspection_queries_tools_send_pass() {
    for query in INTROSPECTION {
        let (errors, cost) = check(query).await;
        assert!(errors.is_empty(), "{errors:?}");
        let (_, depth) = cost.unwrap();
        assert!(
            depth > gql::MAX_DEPTH,
            "{depth}: the fixture no longer tests the exception"
        );
        // And their answer fits.
        let answer = gql::builder().finish().execute(Request::new(query)).await;
        assert!(answer.errors.is_empty(), "{:?}", answer.errors);
    }
}

/// `__type(name: "User") { fields { type { ofType { … name } } } }` with `of_type` `ofType`s.
fn of_type_chain(of_type: usize) -> String {
    format!(
        "__type(name: \"User\") {{ fields {{ type {{ {}name{} }} }} }}",
        "ofType { ".repeat(of_type),
        " }".repeat(of_type)
    )
}

#[tokio::test]
async fn data_queries_keep_the_usual_depth() {
    // The schema has no type that nests in itself, so a data query can't go deep on its own; an
    // introspection query past the usual depth with any data field in it is refused.
    let deep = of_type_chain(11);
    for query in [
        format!("{{ me {{ __typename }} {deep} }}"),
        format!("query A {{ {deep} }} query B {{ emoteModifiers {{ code }} }}"),
    ] {
        let (errors, _) = check(&query).await;
        assert!(
            errors
                .iter()
                .any(|e| e.message == "Query is nested too deep."),
            "{query}: {errors:?}"
        );
    }
    let (errors, cost) = check(&format!("{{ {deep} }}")).await;
    assert!(errors.is_empty(), "{errors:?}");
    assert!(cost.unwrap().1 > gql::MAX_DEPTH);
}

#[tokio::test]
async fn introspection_refuses_type_lists_inside_type_lists() {
    for query in [
        "{ __schema { types { fields { type { fields { name } } } } } }",
        "{ __type(name: \"User\") { fields { type { ofType { interfaces { name } } } } } }",
        "query { ...F } fragment F on Query { __schema { types { possibleTypes { enumValues { name } } } } }",
    ] {
        let (errors, _) = check(query).await;
        assert!(
            errors
                .iter()
                .any(|e| e.message == "Query is nested too deep."),
            "{query}: {errors:?}"
        );
    }
    // Past the introspection depth, even along `ofType` only.
    let (errors, _) = check(&format!(
        "{{ {} }}",
        of_type_chain(gql::MAX_INTROSPECTION_DEPTH)
    ))
    .await;
    assert!(
        errors
            .iter()
            .any(|e| e.message == "Query is nested too deep."),
        "{errors:?}"
    );
}
