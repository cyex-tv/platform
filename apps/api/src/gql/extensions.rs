//! GraphQL extensions: app scopes, the root-field cap, and the socket rules.

use cyex_tv_auth::Caller;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::coded;

/// Requests with a developer API key run no mutations (ADR 0033). App sign-in sessions (ADR 0021) run only the mutations their scopes name and the queries
/// `app::APP_QUERIES` lists (no staff reads). Checked per resolved top-level field, so aliases
/// and fragments change nothing.
pub(super) struct AppScopes;

impl async_graphql::extensions::ExtensionFactory for AppScopes {
    fn create(&self) -> Arc<dyn async_graphql::extensions::Extension> {
        Arc::new(AppScopes)
    }
}

#[async_trait::async_trait]
impl async_graphql::extensions::Extension for AppScopes {
    async fn resolve(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        info: async_graphql::extensions::ResolveInfo<'_>,
        next: async_graphql::extensions::NextResolve<'_>,
    ) -> async_graphql::ServerResult<Option<async_graphql::Value>> {
        // A developer API key (ADR 0033) only reads: it runs signed out, and no mutation runs
        // with it, not even one a signed-out person could.
        let keyed = ctx
            .data_opt::<Option<crate::developers::KeyUse>>()
            .is_some_and(Option::is_some);
        if keyed && info.parent_type == "Mutation" {
            return Err(coded(
                "api_key_read_only",
                "API keys read public data only. Sign in on cyex.tv for anything else.",
            )
            .into_server_error(async_graphql::Pos::default()));
        }
        // An app session holds the scopes it was allowed, cut down to its app's scopes of now
        // (ADR 0083), worked out when the session was read.
        let app = ctx
            .data_opt::<Option<Caller>>()
            .and_then(Option::as_ref)
            .filter(|c| c.app_client.is_some());
        let refused = app.is_some_and(|caller| match info.parent_type {
            "Mutation" => !cyex_tv_auth::app::allows_mutation(&caller.app_scopes, info.name),
            "Query" => !cyex_tv_auth::app::allows_query(&caller.app_scopes, info.name),
            // A `User` field (ADR 0087) is allowed when the query it stands for is, so the user
            // graph opens nothing the root queries keep closed (staff reads among them).
            "User" => super::user::query_of(info.name)
                .is_none_or(|query| !cyex_tv_auth::app::allows_query(&caller.app_scopes, query)),
            _ => false,
        });
        let count = |client: &Caller, metric| {
            if let (Some(state), Some(id)) = (
                ctx.data_opt::<crate::state::AppState>(),
                client.app_client.as_deref(),
            ) {
                state.app_usage.count(id, metric);
            }
        };
        if let Some(caller) = app.filter(|_| refused) {
            count(caller, crate::app_usage::Metric::Refused);
            return Err(coded(
                "insufficient_scope",
                "This app doesn't have permission for this action. Use cyex.tv instead.",
            )
            .into_server_error(async_graphql::Pos::default()));
        }
        // What the app's scopes are used for (ADR 0100): only calls that worked.
        let used = app.and_then(|caller| {
            crate::app_usage::scope_used(&caller.app_scopes, info.parent_type, info.name)
                .map(|scope| (caller, scope))
        });
        let answer = next.run(ctx, info).await;
        if let (Some((caller, scope)), true) = (used, answer.is_ok()) {
            count(caller, crate::app_usage::Metric::Scope(scope));
        }
        answer
    }
}

/// The most selections (fields, inline fragments, spreads) a document may come to with every
/// fragment written out where it is spread. The website's largest document is a few hundred.
pub const MAX_SELECTIONS: usize = 5_000;
/// How deep fragments may nest before a document is refused, as async-graphql's own depth check.
const MAX_FRAGMENT_NESTING: usize = 32;

/// Refuses a document larger than [`MAX_SELECTIONS`] (`too_many_fields`) before anything else
/// walks it: every later check visits a fragment once per spread. Each fragment is counted once
/// here. Must be added after `persisted::PersistedQueries`, which puts the text in.
pub(super) struct SelectionCap;

impl async_graphql::extensions::ExtensionFactory for SelectionCap {
    fn create(&self) -> Arc<dyn async_graphql::extensions::Extension> {
        Arc::new(SelectionCap)
    }
}

/// How many selections `set` comes to; `usize::MAX` for a fragment inside itself or nested past
/// [`MAX_FRAGMENT_NESTING`]. `sizes` holds the fragments counted so far, `None` while one is
/// being counted.
fn selections<'a>(
    set: &'a async_graphql::parser::types::SelectionSet,
    fragments: &'a Fragments,
    sizes: &mut std::collections::HashMap<&'a str, Option<usize>>,
    nesting: usize,
) -> usize {
    use async_graphql::parser::types::Selection;
    let mut total = set.items.len();
    for item in &set.items {
        let inner = match &item.node {
            Selection::Field(f) => {
                selections(&f.node.selection_set.node, fragments, sizes, nesting)
            }
            Selection::InlineFragment(f) => {
                selections(&f.node.selection_set.node, fragments, sizes, nesting)
            }
            Selection::FragmentSpread(f) => {
                let name = f.node.fragment_name.node.as_str();
                match (sizes.get(name), fragments.get(name)) {
                    (Some(known), _) => known.unwrap_or(usize::MAX),
                    // Validation names the unknown fragment.
                    (None, None) => 0,
                    (None, Some(_)) if nesting >= MAX_FRAGMENT_NESTING => usize::MAX,
                    (None, Some(d)) => {
                        sizes.insert(name, None);
                        let size =
                            selections(&d.node.selection_set.node, fragments, sizes, nesting + 1);
                        sizes.insert(name, Some(size));
                        size
                    }
                }
            }
        };
        total = total.saturating_add(inner);
    }
    total
}

/// The size of a whole document: its operations, and its fragments whether used or not.
fn document_size(document: &async_graphql::parser::types::ExecutableDocument) -> usize {
    let mut sizes = std::collections::HashMap::new();
    document
        .operations
        .iter()
        .map(|(_, op)| &op.node.selection_set.node)
        .chain(
            document
                .fragments
                .values()
                .map(|f| &f.node.selection_set.node),
        )
        .fold(0_usize, |sum, set| {
            sum.saturating_add(selections(set, &document.fragments, &mut sizes, 0))
        })
}

#[async_trait::async_trait]
impl async_graphql::extensions::Extension for SelectionCap {
    async fn prepare_request(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        mut request: async_graphql::Request,
        next: async_graphql::extensions::NextPrepareRequest<'_>,
    ) -> async_graphql::ServerResult<async_graphql::Request> {
        // The parsed document stays with the request, so it isn't parsed twice.
        let size = document_size(request.parsed_query()?);
        if size > MAX_SELECTIONS {
            return Err(super::limit_error(
                "too_many_fields",
                "That asks for too much at once. Split it into smaller requests.",
                MAX_SELECTIONS as u64,
                cyex_tv_shared::limit_errors::n(size),
            )
            .into_server_error(async_graphql::Pos::default()));
        }
        next.run(ctx, request).await
    }
}

/// Top-level fields one operation may select, aliases and fragments counted. A backstop behind
/// the complexity limit: no client of ours sends more than a handful.
pub const MAX_ROOT_FIELDS: usize = 50;

/// Refuses an operation selecting more than [`MAX_ROOT_FIELDS`] top-level fields
/// (`too_many_fields`), so one request can't alias the same read hundreds of times.
pub(super) struct RootFieldCap;

impl async_graphql::extensions::ExtensionFactory for RootFieldCap {
    fn create(&self) -> Arc<dyn async_graphql::extensions::Extension> {
        Arc::new(RootFieldCap)
    }
}

/// The fields `set` selects, through fragment spreads and inline fragments; stops counting past
/// `MAX_ROOT_FIELDS`. `seen` keeps a fragment spread twice from being walked twice in one path.
fn root_fields(
    set: &async_graphql::parser::types::SelectionSet,
    fragments: &std::collections::HashMap<
        async_graphql::Name,
        async_graphql::Positioned<async_graphql::parser::types::FragmentDefinition>,
    >,
    depth: usize,
) -> usize {
    use async_graphql::parser::types::Selection;
    // Nobody nests fragments this deep at the top; one that does is refused, not left uncounted.
    if depth > 16 {
        return MAX_ROOT_FIELDS + 1;
    }
    let mut count = 0;
    for item in &set.items {
        count += match &item.node {
            Selection::Field(_) => 1,
            Selection::InlineFragment(f) => {
                root_fields(&f.node.selection_set.node, fragments, depth + 1)
            }
            Selection::FragmentSpread(f) => {
                fragments.get(&f.node.fragment_name.node).map_or(0, |d| {
                    root_fields(&d.node.selection_set.node, fragments, depth + 1)
                })
            }
        };
        if count > MAX_ROOT_FIELDS {
            break;
        }
    }
    count
}

#[async_trait::async_trait]
impl async_graphql::extensions::Extension for RootFieldCap {
    async fn parse_query(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        query: &str,
        variables: &async_graphql::Variables,
        next: async_graphql::extensions::NextParseQuery<'_>,
    ) -> async_graphql::ServerResult<async_graphql::parser::types::ExecutableDocument> {
        let document = next.run(ctx, query, variables).await?;
        if let Some((op, count)) = document.operations.iter().find_map(|(_, op)| {
            let count = root_fields(&op.node.selection_set.node, &document.fragments, 0);
            (count > MAX_ROOT_FIELDS).then_some((op, count))
        }) {
            // The count stops past the limit, so `current` is "more than" `limit`.
            return Err(super::limit_error(
                "too_many_fields",
                "That asks for too much at once. Split it into smaller requests.",
                MAX_ROOT_FIELDS as u64,
                cyex_tv_shared::limit_errors::n(count),
            )
            .into_server_error(op.pos));
        }
        Ok(document)
    }
}

/// How deep an operation may nest (ADR 0008).
pub const MAX_DEPTH: usize = 12;
/// How deep an operation that only reads the schema (`__schema`, `__type`, `__typename`) may
/// nest. The introspection query GraphiQL, Postman, Insomnia and codegen tools send is 15 deep,
/// some go to 18: each `ofType` is one level. [`MAX_TYPE_LISTS`] keeps it cheap.
pub const MAX_INTROSPECTION_DEPTH: usize = 24;
/// How often a schema-only operation may open a list of types or fields inside another on one
/// path. One is what every tool asks (`types { fields { type { ofType … } } }`); a second
/// (`fields { type { fields … } } }`) multiplies the answer by the schema's size again.
pub const MAX_TYPE_LISTS: usize = 1;

/// The `__Type` fields that list more types or fields.
const TYPE_LISTS: [&str; 5] = [
    "fields",
    "inputFields",
    "interfaces",
    "possibleTypes",
    "enumValues",
];

/// The depth limit: [`MAX_DEPTH`], or [`MAX_INTROSPECTION_DEPTH`] for a document whose every
/// operation only reads the schema, so introspection tools work while data queries keep the
/// usual limit.
#[derive(Default)]
pub(super) struct DepthLimit {
    schema_only: AtomicBool,
}

impl async_graphql::extensions::ExtensionFactory for DepthLimit {
    fn create(&self) -> Arc<dyn async_graphql::extensions::Extension> {
        Arc::new(DepthLimit::default())
    }
}

type Fragments = std::collections::HashMap<
    async_graphql::Name,
    async_graphql::Positioned<async_graphql::parser::types::FragmentDefinition>,
>;

/// Whether `set` selects only introspection fields, through fragments.
fn schema_only(
    set: &async_graphql::parser::types::SelectionSet,
    fragments: &Fragments,
    depth: usize,
) -> bool {
    use async_graphql::parser::types::Selection;
    depth <= 16
        && set.items.iter().all(|item| match &item.node {
            Selection::Field(f) => f.node.name.node.starts_with("__"),
            Selection::InlineFragment(f) => {
                schema_only(&f.node.selection_set.node, fragments, depth + 1)
            }
            Selection::FragmentSpread(f) => fragments
                .get(&f.node.fragment_name.node)
                .is_some_and(|d| schema_only(&d.node.selection_set.node, fragments, depth + 1)),
        })
}

/// The most type lists ([`TYPE_LISTS`]) opened inside one another on any path of `set`.
fn type_lists(
    set: &async_graphql::parser::types::SelectionSet,
    fragments: &Fragments,
    depth: usize,
) -> usize {
    use async_graphql::parser::types::Selection;
    // Fragments can't cycle in a valid document; past this depth validation refuses it anyway.
    if depth > MAX_INTROSPECTION_DEPTH + 16 {
        return 0;
    }
    set.items
        .iter()
        .map(|item| match &item.node {
            Selection::Field(f) => {
                let own = usize::from(TYPE_LISTS.contains(&f.node.name.node.as_str()));
                own + type_lists(&f.node.selection_set.node, fragments, depth + 1)
            }
            Selection::InlineFragment(f) => {
                type_lists(&f.node.selection_set.node, fragments, depth + 1)
            }
            Selection::FragmentSpread(f) => {
                fragments.get(&f.node.fragment_name.node).map_or(0, |d| {
                    type_lists(&d.node.selection_set.node, fragments, depth + 1)
                })
            }
        })
        .max()
        .unwrap_or(0)
}

#[async_trait::async_trait]
impl async_graphql::extensions::Extension for DepthLimit {
    async fn parse_query(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        query: &str,
        variables: &async_graphql::Variables,
        next: async_graphql::extensions::NextParseQuery<'_>,
    ) -> async_graphql::ServerResult<async_graphql::parser::types::ExecutableDocument> {
        let document = next.run(ctx, query, variables).await?;
        let only = document
            .operations
            .iter()
            .all(|(_, op)| schema_only(&op.node.selection_set.node, &document.fragments, 0));
        if only
            && let Some((_, op)) = document.operations.iter().find(|(_, op)| {
                type_lists(&op.node.selection_set.node, &document.fragments, 0) > MAX_TYPE_LISTS
            })
        {
            return Err(async_graphql::ServerError::new(
                "Query is nested too deep.",
                Some(op.pos),
            ));
        }
        self.schema_only.store(only, Ordering::Relaxed);
        Ok(document)
    }

    async fn validation(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        next: async_graphql::extensions::NextValidation<'_>,
    ) -> Result<async_graphql::ValidationResult, Vec<async_graphql::ServerError>> {
        let result = next.run(ctx).await?;
        let limit = if self.schema_only.load(Ordering::Relaxed) {
            MAX_INTROSPECTION_DEPTH
        } else {
            MAX_DEPTH
        };
        if result.depth > limit {
            return Err(vec![async_graphql::ServerError::new(
                "Query is nested too deep.",
                None,
            )]);
        }
        Ok(result)
    }
}

/// The largest body `POST /v1/gql` reads: a document and its variables. Files go through REST.
pub const MAX_BODY: usize = 512 * 1024;

/// Reads the body of `POST /v1/gql` up to [`MAX_BODY`] (`413 too_large`), and refuses the
/// multipart form, which this API has no use for (`415 json_only`).
pub async fn body_limit(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    use cyex_tv_shared::error::ApiError;

    let multipart = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.trim_start()
                .to_ascii_lowercase()
                .starts_with("multipart/")
        });
    if multipart {
        return ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "json_only",
            "Send GraphQL requests as JSON.",
        )
        .into_response();
    }
    let (parts, body) = request.into_parts();
    match axum::body::to_bytes(body, MAX_BODY).await {
        Ok(bytes) => {
            next.run(axum::extract::Request::from_parts(parts, bytes.into()))
                .await
        }
        Err(_) => ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            "That request is too large. Split it into smaller ones.",
        )
        .into_response(),
    }
}

/// The largest message (and frame) `/v1/gql/ws` reads. A subscribe message is a small document
/// and its variables; anything larger closes the socket.
pub const MAX_SOCKET_MESSAGE: usize = 64 * 1024;
/// A socket that hasn't sent `connection_init` this long after opening is closed (`4408`, as
/// `graphql-transport-ws` says).
pub const SOCKET_INIT_DEADLINE: Duration = Duration::from_secs(10);
/// The server pings every socket this often; browsers and socket libraries answer on their own.
pub const SOCKET_PING_EVERY: Duration = Duration::from_secs(30);
/// A socket the server has heard nothing from (no message, no pong) this long is closed.
pub const SOCKET_IDLE: Duration = Duration::from_secs(90);

/// Serves one `/v1/gql/ws` socket: the GraphQL protocol, plus the connection rules above
/// (`connection_init` deadline, server pings, idle timeout).
pub async fn serve_socket(
    socket: axum::extract::ws::WebSocket,
    schema: super::ApiSchema,
    protocol: async_graphql_axum::GraphQLProtocol,
) {
    use axum::extract::ws::{CloseFrame, Message};
    use futures_util::{SinkExt, StreamExt};

    let (mut out, input) = socket.split();
    let heard = Arc::new(Mutex::new(Instant::now()));
    let input = {
        let heard = heard.clone();
        input.inspect(move |msg| {
            if msg.is_ok() {
                *heard.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
            }
        })
    };
    // The protocol writes into a channel; this loop owns the socket's sending half, so it can
    // also ping and close.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Message>(32);
    let sink = futures_util::sink::unfold(tx, |tx, msg: Message| async move {
        tx.send(msg).await.map(|()| tx)
    });
    let initialised = Arc::new(AtomicBool::new(false));
    let mut data = async_graphql::Data::default();
    data.insert(SocketConnection::default());
    let graphql = {
        let initialised = initialised.clone();
        async_graphql_axum::GraphQLWebSocket::new_with_pair(sink, input, schema, protocol)
            .with_data(data)
            .on_connection_init(move |_| {
                initialised.store(true, Ordering::Release);
                std::future::ready(Ok(async_graphql::Data::default()))
            })
            .serve()
    };
    tokio::pin!(graphql);
    let deadline = tokio::time::sleep(SOCKET_INIT_DEADLINE);
    tokio::pin!(deadline);
    let mut ping = tokio::time::interval_at(
        tokio::time::Instant::now() + SOCKET_PING_EVERY,
        SOCKET_PING_EVERY,
    );
    let close = loop {
        tokio::select! {
            () = &mut graphql => break None,
            Some(msg) = rx.recv() => {
                if out.send(msg).await.is_err() {
                    return;
                }
            }
            () = &mut deadline, if !initialised.load(Ordering::Acquire) => {
                break Some((4408, "Connection initialisation timeout"));
            }
            _ = ping.tick() => {
                let quiet = heard.lock().unwrap_or_else(PoisonError::into_inner).elapsed();
                if quiet >= SOCKET_IDLE {
                    break Some((3008, "timeout"));
                }
                if out.send(Message::Ping(Default::default())).await.is_err() {
                    return;
                }
            }
        }
    };
    // What the protocol wrote last (its own close frame, say) is still in the channel.
    while let Ok(msg) = rx.try_recv() {
        if out.send(msg).await.is_err() {
            return;
        }
    }
    if let Some((code, reason)) = close {
        let _ = out
            .send(Message::Close(Some(CloseFrame {
                code,
                reason: reason.into(),
            })))
            .await;
    }
    let _ = out.close().await;
}

/// Subscription streams one `/v1/gql/ws` connection may hold at once.
pub const MAX_SOCKET_SUBSCRIPTIONS: usize = 8;

/// Connection data for one `/v1/gql/ws` socket: marks requests as coming over the socket and
/// counts the subscription streams it holds.
#[derive(Default)]
pub struct SocketConnection {
    streams: Arc<AtomicUsize>,
}

impl SocketConnection {
    /// Take a stream slot, or `None` when the connection holds the most it may.
    pub(super) fn take_slot(&self) -> Option<StreamSlot> {
        let slot = StreamSlot(self.streams.clone());
        // Over the limit, the slot is given straight back as it drops.
        (self.streams.fetch_add(1, Ordering::AcqRel) < MAX_SOCKET_SUBSCRIPTIONS).then_some(slot)
    }
}

/// One subscription stream's place in its connection's count, given back when the stream ends.
pub(super) struct StreamSlot(Arc<AtomicUsize>);

impl Drop for StreamSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The socket runs subscriptions only. async-graphql would otherwise run a query or mutation sent
/// as a `subscribe` message once, outside the `POST /v1/gql` rate limits. A document sent over the
/// socket may hold subscription operations only; over HTTP there is no [`SocketConnection`], so
/// everything passes.
pub(super) struct SocketRunsSubscriptionsOnly;

impl async_graphql::extensions::ExtensionFactory for SocketRunsSubscriptionsOnly {
    fn create(&self) -> Arc<dyn async_graphql::extensions::Extension> {
        Arc::new(SocketRunsSubscriptionsOnly)
    }
}

#[async_trait::async_trait]
impl async_graphql::extensions::Extension for SocketRunsSubscriptionsOnly {
    async fn parse_query(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        query: &str,
        variables: &async_graphql::Variables,
        next: async_graphql::extensions::NextParseQuery<'_>,
    ) -> async_graphql::ServerResult<async_graphql::parser::types::ExecutableDocument> {
        let document = next.run(ctx, query, variables).await?;
        if ctx.data_opt::<SocketConnection>().is_some()
            && let Some((_, op)) = document.operations.iter().find(|(_, op)| {
                op.node.ty != async_graphql::parser::types::OperationType::Subscription
            })
        {
            return Err(coded(
                "subscriptions_only",
                "The socket runs subscriptions only. Send queries and mutations to POST /v1/gql.",
            )
            .into_server_error(op.pos));
        }
        Ok(document)
    }
}
