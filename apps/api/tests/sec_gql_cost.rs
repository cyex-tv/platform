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
use cyex_tv_api::gql::{self, MAX_ROOT_FIELDS, MAX_SELECTIONS};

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
    let stop = StopAfterValidation::default();
    let schema = gql::builder().extension(stop.clone()).finish();
    // A list field's weight is read from its `ids`, so a document that takes them as a variable
    // is validated with one ID, as the website sends it.
    let mut request = Request::new(query);
    if query.contains("$ids: [ID!]!") {
        request = request.variables(Variables::from_json(serde_json::json!({ "ids": ["1"] })));
    }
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
            "query {{ ...c0 }} {} fragment c9000 on Query {{ __typename }}",
            (0..9_000)
                .map(|i| format!("fragment c{i} on Query {{ ...c{} }} ", i + 1))
                .collect::<String>()
        ),
        format!("{{ {} }}", "__typename ".repeat(MAX_SELECTIONS + 1)),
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
