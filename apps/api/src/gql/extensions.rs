//! GraphQL extensions: app scopes, the caps on a document and on its answer, and the socket rules.

use cyex_tv_auth::Caller;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use async_graphql::parser::types::{Directive, ExecutableDocument, Selection, SelectionSet};
use async_graphql::{Name, Positioned, QueryPathSegment, Value};
use tokio::sync::Notify;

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

/// Whether an app session may not have this field. An app held to its scopes (`only_scopes`,
/// ADR 0122) has what they name and nothing else.
fn refused(caller: &Caller, parent: &str, field: &str) -> bool {
    use cyex_tv_auth::app;
    match parent {
        "Mutation" => !app::allows_mutation(&caller.app_scopes, field),
        "Query" => !app::may_query(caller, field),
        // A `User` field (ADR 0087) is allowed when the query it stands for is, so the user
        // graph opens nothing the root queries keep closed (staff reads among them).
        "User" => {
            caller.only_scopes
                || super::user::query_of(field).is_none_or(|query| !app::may_query(caller, query))
        }
        "Subscription" => caller.only_scopes,
        _ => false,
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
        let refused = app.is_some_and(|caller| refused(caller, info.parent_type, info.name));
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
/// fragment written out where it is spread. The website's largest document is a few hundred, and
/// the complexity limit stops one of a thousand fields.
pub const MAX_SELECTIONS: usize = 1_500;
/// The most values a document's arguments may come to with every variable written out where it is
/// used, as the library does it: a list of 2,000 IDs may stand in nine places.
pub const MAX_VALUES: usize = 20_000;
/// The longest name in a query, in bytes. Two fields that don't go together are named in an error,
/// each such pair in one of its own.
pub const MAX_NAME: usize = 100;
/// The longest query text, in bytes: the website's longest is under 2 KB. Lists belong in the
/// variables.
pub const MAX_QUERY_BYTES: usize = 32 * 1024;
/// The most arguments one field or directive may be given, several times what any takes: they are
/// compared with each other when the document is checked.
pub const MAX_ARGUMENTS: usize = 50;
/// The most directives on one field.
pub const MAX_DIRECTIVES: usize = 8;
/// How deep fragments may nest before a document is refused, as async-graphql's own depth check.
const MAX_FRAGMENT_NESTING: usize = 32;
/// How deep the brackets of a query may nest: its selections ([`MAX_INTROSPECTION_DEPTH`]) and the
/// lists and objects in an argument, with room to spare.
pub const MAX_BRACKETS: usize = 64;

/// Refuses a query longer than [`MAX_QUERY_BYTES`] (`too_large`), nested deeper than
/// [`MAX_BRACKETS`] or with a name longer than [`MAX_NAME`] before it is parsed, and a document
/// larger than [`MAX_SELECTIONS`] or [`MAX_VALUES`] (`too_many_fields`) before anything else walks
/// it: every later check visits a fragment once per spread. Each fragment is counted once here.
/// Must be added after `persisted::PersistedQueries`, which puts the text in.
pub(super) struct SelectionCap;

impl async_graphql::extensions::ExtensionFactory for SelectionCap {
    fn create(&self) -> Arc<dyn async_graphql::extensions::Extension> {
        Arc::new(SelectionCap)
    }
}

/// What a query's text looks like, read as the parser reads it: what stands in strings and
/// comments doesn't count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shape {
    /// How deep its brackets nest. The parser calls itself for every list and object in an
    /// argument, with no limit of its own, and a stack that runs out ends the whole process.
    depth: usize,
    /// Its longest name, in bytes.
    name: usize,
}

fn shape(query: &str) -> Shape {
    const BLOCK: &[u8] = b"\"\"\"";
    let mut rest = query.as_bytes();
    let mut out = Shape::default();
    let (mut depth, mut name) = (0_usize, 0_usize);
    // Once a block string has no end, no later one has: it is looked for once.
    let mut unclosed = false;
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            name += 1;
            out.name = out.name.max(name);
            continue;
        }
        name = 0;
        match byte {
            b'[' | b'{' | b'(' => {
                depth += 1;
                out.depth = out.depth.max(depth);
            }
            b']' | b'}' | b')' => depth = depth.saturating_sub(1),
            b'#' => {
                let end = after.iter().position(|b| matches!(b, b'\n' | b'\r'));
                rest = &after[end.unwrap_or(after.len())..];
            }
            b'"' => {
                let block = after.strip_prefix(&BLOCK[1..]).filter(|_| !unclosed);
                let text = block.and_then(past_block);
                unclosed |= block.is_some() && text.is_none();
                rest = text.unwrap_or_else(|| past_string(after));
            }
            _ => {}
        }
    }
    out
}

/// What follows a block string, from after its opening quotes; `None` when nothing closes it (the
/// parser takes the first two quotes for an empty string then).
fn past_block(mut text: &[u8]) -> Option<&[u8]> {
    loop {
        if let Some(escaped) = text.strip_prefix(b"\\\"\"\"") {
            text = escaped;
        } else if let Some(after) = text.strip_prefix(b"\"\"\"") {
            return Some(after);
        } else {
            text = text.split_first()?.1;
        }
    }
}

/// What follows a string, from after its opening quote. One that isn't closed on its line isn't a
/// string, and the parser refuses the query.
fn past_string(mut text: &[u8]) -> &[u8] {
    while let Some((&byte, after)) = text.split_first() {
        text = match byte {
            b'"' => return after,
            b'\\' => after.get(1..).unwrap_or_default(),
            b'\n' | b'\r' => return text,
            _ => after,
        };
    }
    text
}

/// The values in `value`, itself included; a long text counts as several.
fn values(value: &Value) -> usize {
    match value {
        Value::List(items) => items.iter().fold(1, |sum, v| values(v).saturating_add(sum)),
        Value::Object(fields) => fields
            .values()
            .fold(1, |sum, v| values(v).saturating_add(sum)),
        Value::String(text) => 1 + text.len() / 64,
        _ => 1,
    }
}

/// How large a document, or a part of it, is.
#[derive(Clone, Copy, Debug, Default)]
struct Size {
    /// Its selections, arguments and directives.
    selections: usize,
    /// The values in its arguments, with the variables written out.
    values: usize,
}

impl Size {
    const TOO_LARGE: Self = Self {
        selections: usize::MAX,
        values: 0,
    };

    fn of(selections: usize) -> Self {
        Self {
            selections,
            values: 0,
        }
    }

    fn and(self, other: Self) -> Self {
        Self {
            selections: self.selections.saturating_add(other.selections),
            values: self.values.saturating_add(other.values),
        }
    }
}

/// Counts a document. A field or directive with more than [`MAX_ARGUMENTS`], and a fragment inside
/// itself or nested past [`MAX_FRAGMENT_NESTING`], make it too large.
struct Measure<'a> {
    fragments: &'a Fragments,
    /// The [`values`] of each variable: as sent, else its default.
    variables: HashMap<Name, usize>,
    /// The fragments counted so far, `None` while one is being counted.
    sizes: HashMap<&'a str, Option<Size>>,
}

impl<'a> Measure<'a> {
    /// Arguments: how many, and their values. `write` writes one out with what it is given for a
    /// variable's name.
    fn arguments<V>(
        &self,
        all: &[(Positioned<Name>, Positioned<V>)],
        write: impl Fn(&V, &mut dyn FnMut(Name) -> Result<Value, ()>) -> Result<Value, ()>,
    ) -> Size {
        if all.len() > MAX_ARGUMENTS {
            return Size::TOO_LARGE;
        }
        all.iter().fold(Size::of(all.len()), |sum, (_, given)| {
            let mut sent = 0_usize;
            let rest = write(&given.node, &mut |name| {
                sent = sent.saturating_add(self.variables.get(&name).copied().unwrap_or(1));
                Ok(Value::Null)
            });
            sum.and(Size {
                selections: 0,
                values: rest.map_or(0, |v| values(&v)).saturating_add(sent),
            })
        })
    }

    /// Directives: themselves and their arguments.
    fn directives(&self, all: &[Positioned<Directive>]) -> Size {
        all.iter().fold(Size::of(all.len()), |sum, d| {
            sum.and(self.arguments(&d.node.arguments, |v, name| v.clone().into_const_with(name)))
        })
    }

    /// A selection set, with the arguments and directives in it.
    fn selections(&mut self, set: &'a SelectionSet, nesting: usize) -> Size {
        let mut total = Size::of(set.items.len());
        for item in &set.items {
            let inner = match &item.node {
                Selection::Field(f) => self
                    .arguments(&f.node.arguments, |v, name| v.clone().into_const_with(name))
                    .and(self.directives(&f.node.directives))
                    .and(self.selections(&f.node.selection_set.node, nesting)),
                // Twice: every inline fragment around a field has it compared once more.
                Selection::InlineFragment(f) => {
                    let inner = self.selections(&f.node.selection_set.node, nesting);
                    inner.and(inner).and(self.directives(&f.node.directives))
                }
                Selection::FragmentSpread(f) => self
                    .fragment(f.node.fragment_name.node.as_str(), nesting)
                    .and(self.directives(&f.node.directives)),
            };
            total = total.and(inner);
        }
        total
    }

    fn fragment(&mut self, name: &'a str, nesting: usize) -> Size {
        match (self.sizes.get(name), self.fragments.get(name)) {
            (Some(known), _) => known.unwrap_or(Size::TOO_LARGE),
            // Validation names the unknown fragment.
            (None, None) => Size::default(),
            (None, Some(_)) if nesting >= MAX_FRAGMENT_NESTING => Size::TOO_LARGE,
            (None, Some(d)) => {
                self.sizes.insert(name, None);
                let size = self.selections(&d.node.selection_set.node, nesting + 1);
                self.sizes.insert(name, Some(size));
                size
            }
        }
    }
}

/// The size of a whole document: its operations with their variables, and its fragments whether
/// used or not. `variables` are the [`values`] of the ones sent.
fn document_size(document: &ExecutableDocument, mut variables: HashMap<Name, usize>) -> Size {
    let mut heads = Size::default();
    for (_, op) in document.operations.iter() {
        heads = heads.and(Size::of(op.node.variable_definitions.len()));
        for defined in &op.node.variable_definitions {
            if let Some(default) = &defined.node.default_value {
                let size = values(&default.node);
                heads.values = heads.values.saturating_add(size);
                let known = variables.entry(defined.node.name.node.clone()).or_default();
                *known = size.max(*known);
            }
        }
    }
    let mut measure = Measure {
        fragments: &document.fragments,
        variables,
        sizes: HashMap::new(),
    };
    for (_, op) in document.operations.iter() {
        heads = heads
            .and(measure.directives(&op.node.directives))
            .and(measure.selections(&op.node.selection_set.node, 0));
    }
    document.fragments.values().fold(heads, |sum, f| {
        sum.and(measure.selections(&f.node.selection_set.node, 0))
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
        if request.query.len() > MAX_QUERY_BYTES {
            return Err(super::limit_error(
                "too_large",
                "That query is too long. Split it into smaller ones, and send lists as variables.",
                MAX_QUERY_BYTES as u64,
                cyex_tv_shared::limit_errors::n(request.query.len()),
            )
            .into_server_error(async_graphql::Pos::default()));
        }
        let shape = shape(&request.query);
        if shape.depth > MAX_BRACKETS {
            return Err(async_graphql::ServerError::new(
                "Query is nested too deep.",
                None,
            ));
        }
        if shape.name > MAX_NAME {
            return Err(async_graphql::ServerError::new(
                "A name in a query can have at most 100 characters.",
                None,
            ));
        }
        let sent = request.variables.iter();
        let sent = sent.map(|(name, v)| (name.clone(), values(v))).collect();
        // The parsed document stays with the request, so it isn't parsed twice.
        let size = document_size(request.parsed_query()?, sent);
        for (is, limit) in [(size.selections, MAX_SELECTIONS), (size.values, MAX_VALUES)] {
            if is > limit {
                return Err(super::limit_error(
                    "too_many_fields",
                    "That asks for too much at once. Split it into smaller requests.",
                    limit as u64,
                    cyex_tv_shared::limit_errors::n(is),
                )
                .into_server_error(async_graphql::Pos::default()));
            }
        }
        next.run(ctx, request).await
    }
}

/// What an object adds to the size of an answer besides its fields: about what it takes in memory
/// compared with them.
const OBJECT_SIZE: usize = 4;
/// The largest answer: its fields, [`OBJECT_SIZE`] for each object and one for each plain value of a
/// list, over everything its lists hold. A set of 2,500 emotes with all their files comes to it. The
/// whole answer is built in memory (up to 100 MB for this), and then the JSON made of it.
pub const MAX_ANSWER: usize = 600_000;
/// The largest that all answers may be together, from their first field until they are sent.
pub const MAX_ANSWERS: usize = 1_000_000;
/// Answers up to this size may take half as much again: large ones wait first.
pub const SMALL_ANSWER: usize = 50_000;
/// How long one answer waits for room in all, when the others have taken it. The website's answer
/// for a full page of a set (2.000 emotes with their files) comes to about 570.000, so a second one
/// waits until the first was built: a moment, after which only its JSON counts.
const ROOM_WAIT: Duration = Duration::from_secs(4);
/// About how many bytes of memory one of an answer's size stands for.
const BYTES_EACH: usize = 160;
/// An answer counts as one more request for each of these it comes to.
const ANSWER_PER_REQUEST: usize = 100_000;

/// What all answers take; the schema's is shared by every request's.
#[derive(Default)]
struct Together {
    size: AtomicUsize,
    /// How much of it belongs to answers that wait for room themselves.
    waiting: AtomicUsize,
    /// Told whenever some is given back.
    freed: Notify,
}

/// The room an answer takes among all of them, given back when nobody holds it any more.
#[derive(Default)]
struct Room {
    size: AtomicUsize,
    together: Arc<Together>,
    /// How many of its objects wait for room, and what it counted as when the first did.
    waits: AtomicUsize,
    waits_with: AtomicUsize,
}

/// Counts an answer among those that wait, until it is dropped.
struct Waiting<'a>(&'a Room);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let room = self.0;
        if room.waits.fetch_sub(1, Ordering::Relaxed) == 1 {
            let counted = room.waits_with.load(Ordering::Relaxed);
            room.together.waiting.fetch_sub(counted, Ordering::Relaxed);
        }
    }
}

/// How much all answers may take together for one of `size` to grow.
fn most_together(size: usize) -> usize {
    if size > SMALL_ANSWER {
        MAX_ANSWERS
    } else {
        MAX_ANSWERS + MAX_ANSWERS / 2
    }
}

impl Room {
    fn among(together: Arc<Together>) -> Self {
        Self {
            size: AtomicUsize::new(0),
            together,
            waits: AtomicUsize::new(0),
            waits_with: AtomicUsize::new(0),
        }
    }

    /// Takes `more` when there is room for it. An answer that gets too large itself is counted
    /// anyway: it is cut, and its error says how large it is.
    fn take(&self, more: usize) -> bool {
        let size = self.size() + more;
        let taken = self
            .together
            .size
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |all| {
                let all = all + more;
                (size > MAX_ANSWER || all <= most_together(size)).then_some(all)
            });
        if taken.is_ok() {
            self.size.fetch_add(more, Ordering::Relaxed);
        }
        taken.is_ok()
    }

    fn wait(&self) -> Waiting<'_> {
        if self.waits.fetch_add(1, Ordering::Relaxed) == 0 {
            let size = self.size();
            self.waits_with.store(size, Ordering::Relaxed);
            self.together.waiting.fetch_add(size, Ordering::Relaxed);
        }
        Waiting(self)
    }

    /// Takes `more` as soon as there is room. False at once when there won't be any: the answers
    /// that wait, this one included, only give theirs back when they are done.
    async fn take_later(&self, more: usize) -> bool {
        let _waiting = self.wait();
        loop {
            // Listens before it looks, so room given back in between isn't missed.
            let freed = self.together.freed.notified();
            if self.take(more) {
                return true;
            }
            let waiting = self.together.waiting.load(Ordering::Relaxed);
            if waiting + more > most_together(self.size() + more) {
                return false;
            }
            freed.await;
        }
    }

    fn size(&self) -> usize {
        self.size.load(Ordering::Relaxed)
    }

    /// Keeps at most `size`.
    fn shrink(&self, size: usize) {
        let before = self.size.fetch_min(size, Ordering::Relaxed);
        if before > size {
            self.together
                .size
                .fetch_sub(before - size, Ordering::Relaxed);
            self.together.freed.notify_waiters();
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.shrink(0);
    }
}

/// Keeps the room of an answer after it was built. Whoever sends it puts one into the request's
/// data and holds on to a clone; without one the room is given back at once.
#[derive(Clone, Default)]
pub struct AnswerHeld(Arc<OnceLock<Arc<Room>>>);

impl AnswerHeld {
    /// How large the answer is.
    pub fn size(&self) -> usize {
        self.0.get().map_or(0, |room| room.size())
    }

    /// `response`, with the room its JSON takes held until it is sent or its client is gone.
    pub fn until_sent(
        self,
        response: axum::response::Response,
        place: Option<cyex_tv_shared::ratelimit::OpenSlot>,
    ) -> axum::response::Response {
        use axum::body::HttpBody;
        use http_body_util::BodyExt;
        let (mut parts, body) = response.into_parts();
        if let Some(bytes) = body.size_hint().exact().filter(|n| *n > 0) {
            if let Some(room) = self.0.get() {
                room.shrink(usize::try_from(bytes).unwrap_or(usize::MAX) / BYTES_EACH);
            }
            // The body below doesn't say its length any more.
            parts
                .headers
                .insert(axum::http::header::CONTENT_LENGTH, bytes.into());
        }
        let body = body.map_frame(move |frame| {
            let _ = (&self, &place);
            frame
        });
        axum::response::Response::from_parts(parts, axum::body::Body::new(body))
    }
}

/// Cuts an answer at [`MAX_ANSWER`], or when all of them pass [`MAX_ANSWERS`] and no room came free
/// within [`ROOM_WAIT`]: the rest of it is null, with a `too_many_fields` or `busy` error. The complexity limit reads the document alone,
/// so it can't know how long a list is, and it leaves `__typename` out.
#[derive(Default)]
pub(super) struct AnswerCap {
    room: Arc<Room>,
    /// Whether this one was cut for the others' sake.
    crowded: AtomicBool,
    /// Until when it waits for room, once it had to.
    wait_until: Mutex<Option<Instant>>,
    /// How many fields each of the document's fragments selects itself.
    fragments: OnceLock<HashMap<String, usize>>,
}

impl async_graphql::extensions::ExtensionFactory for AnswerCap {
    fn create(&self) -> Arc<dyn async_graphql::extensions::Extension> {
        Arc::new(AnswerCap {
            room: Arc::new(Room::among(self.room.together.clone())),
            ..AnswerCap::default()
        })
    }
}

impl AnswerCap {
    /// Adds an object with `fields` fields, or a plain value, which counts as an `item` of a list
    /// only. Whether it may be built, which may take a wait for room.
    async fn add(&self, fields: usize, item: bool) -> bool {
        let own = if fields == 0 {
            usize::from(item)
        } else {
            fields + OBJECT_SIZE
        };
        // Cut already: the rest doesn't wait again.
        if self.crowded.load(Ordering::Relaxed) {
            return false;
        }
        if own > 0 && !self.room.take(own) {
            let until = *self
                .wait_until
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_with(|| Instant::now() + ROOM_WAIT);
            let left = until.saturating_duration_since(Instant::now());
            let taken = tokio::time::timeout(left, self.room.take_later(own)).await;
            if !taken.unwrap_or(false) {
                self.crowded.store(true, Ordering::Relaxed);
                return false;
            }
        }
        self.room.size() <= MAX_ANSWER
    }
}

/// How many fields `set` selects itself, not those inside them. `fragment` says it for one by
/// its name.
fn width(set: &SelectionSet, fragment: &mut dyn FnMut(&str) -> usize) -> usize {
    set.items.iter().fold(0_usize, |sum, item| {
        sum.saturating_add(match &item.node {
            Selection::Field(_) => 1,
            Selection::InlineFragment(f) => width(&f.node.selection_set.node, fragment),
            Selection::FragmentSpread(f) => fragment(f.node.fragment_name.node.as_str()),
        })
    })
}

/// [`width`] of a fragment. [`SelectionCap`] has refused one that contains itself.
fn fragment_width(name: &str, fragments: &Fragments, known: &mut HashMap<String, usize>) -> usize {
    if let Some(known) = known.get(name) {
        return *known;
    }
    let own = fragments.get(name).map_or(0, |f| {
        width(&f.node.selection_set.node, &mut |inner| {
            fragment_width(inner, fragments, known)
        })
    });
    known.insert(name.to_owned(), own);
    own
}

#[async_trait::async_trait]
impl async_graphql::extensions::Extension for AnswerCap {
    async fn parse_query(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        query: &str,
        variables: &async_graphql::Variables,
        next: async_graphql::extensions::NextParseQuery<'_>,
    ) -> async_graphql::ServerResult<async_graphql::parser::types::ExecutableDocument> {
        let document = next.run(ctx, query, variables).await?;
        let mut widths = HashMap::new();
        for name in document.fragments.keys() {
            fragment_width(name, &document.fragments, &mut widths);
        }
        let _ = self.fragments.set(widths);
        Ok(document)
    }

    async fn execute(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        operation_name: Option<&str>,
        next: async_graphql::extensions::NextExecute<'_>,
    ) -> async_graphql::Response {
        let mut response = next.run(ctx, operation_name).await;
        // A subscription's next event waits anew.
        *self
            .wait_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        let size = self.room.size();
        if size > MAX_ANSWER {
            response.errors.push(
                super::limit_error(
                    "too_many_fields",
                    "That asks for too much at once. Split it into smaller requests.",
                    MAX_ANSWER as u64,
                    cyex_tv_shared::limit_errors::n(size),
                )
                .into_server_error(async_graphql::Pos::default()),
            );
        } else if self.crowded.swap(false, Ordering::Relaxed) {
            response.errors.push(
                coded(
                    "busy",
                    "A lot is being read right now. Try again in a few seconds.",
                )
                .into_server_error(async_graphql::Pos::default()),
            );
        }
        count_more(ctx, size / ANSWER_PER_REQUEST);
        match ctx.data_opt::<AnswerHeld>() {
            Some(held) => drop(held.0.set(self.room.clone())),
            // A subscription comes by here for each of its events, and keeps none of them.
            None => self.room.shrink(0),
        }
        response
    }

    async fn resolve(
        &self,
        ctx: &async_graphql::extensions::ExtensionContext<'_>,
        info: async_graphql::extensions::ResolveInfo<'_>,
        next: async_graphql::extensions::NextResolve<'_>,
    ) -> async_graphql::ServerResult<Option<async_graphql::Value>> {
        // A list comes by here itself and once for each of its items.
        let fields = width(&info.field.selection_set.node, &mut |name| {
            let known = self.fragments.get().and_then(|f| f.get(name));
            known.copied().unwrap_or(0)
        });
        let item = matches!(info.path_node.segment, QueryPathSegment::Index(_));
        if !self.add(fields, item).await {
            // Not `None`: async-graphql expects a value for a list's item.
            return Ok(Some(async_graphql::Value::Null));
        }
        next.run(ctx, info).await
    }
}

/// Counts the request being answered as `more` others against the limit it came in by: its
/// address's, or that of the account whose developer key it has.
fn count_more(ctx: &async_graphql::extensions::ExtensionContext<'_>, more: usize) {
    let (Some(state), Some(ip)) = (
        ctx.data_opt::<crate::state::AppState>(),
        ctx.data_opt::<crate::limits::ClientIp>(),
    ) else {
        return;
    };
    let key = ctx.data_opt::<Option<crate::developers::KeyUse>>();
    let (limit, who) = match key.copied().flatten() {
        Some(key) => (
            &state.limits.api_key_account,
            cyex_tv_db::ids::to_text(key.account_id),
        ),
        None => (&state.limits.gql, ip.0.clone()),
    };
    for _ in 0..more {
        if limit.check(&who).is_err() {
            break;
        }
    }
}

/// Top-level fields one operation may select, aliases and fragments counted. A backstop behind
/// the complexity limit: no client of ours sends more than a handful.
pub const MAX_ROOT_FIELDS: usize = 50;
/// Each of these many top-level fields after the first ones counts as one more request: most of
/// them ask the database something, and few carry a weight of their own.
const ROOT_FIELDS_PER_REQUEST: usize = 10;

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
fn root_fields(set: &SelectionSet, fragments: &Fragments, depth: usize) -> usize {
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
        let mut most = 0;
        for (_, op) in document.operations.iter() {
            let count = root_fields(&op.node.selection_set.node, &document.fragments, 0);
            if count > MAX_ROOT_FIELDS {
                // The count stops past the limit, so `current` is "more than" `limit`.
                return Err(super::limit_error(
                    "too_many_fields",
                    "That asks for too much at once. Split it into smaller requests.",
                    MAX_ROOT_FIELDS as u64,
                    cyex_tv_shared::limit_errors::n(count),
                )
                .into_server_error(op.pos));
            }
            most = most.max(count);
        }
        count_more(ctx, most.saturating_sub(1) / ROOT_FIELDS_PER_REQUEST);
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

type Fragments = HashMap<
    async_graphql::Name,
    async_graphql::Positioned<async_graphql::parser::types::FragmentDefinition>,
>;

/// Whether `set` selects only introspection fields, through fragments.
fn schema_only(set: &SelectionSet, fragments: &Fragments, depth: usize) -> bool {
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
fn type_lists(set: &SelectionSet, fragments: &Fragments, depth: usize) -> usize {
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

/// The messages a socket may send a second, over time: each may hold a document to check. One
/// that sends more is closed (`1008`).
pub const SOCKET_MESSAGES_PER_SECOND: f64 = 10.0;
/// The messages it may send at once: a page that ends all its subscriptions and starts others.
pub const SOCKET_BURST: f64 = 40.0;

/// How many messages a socket may still send now.
struct Allowance {
    left: f64,
    at: Instant,
}

impl Allowance {
    /// Whether one more is fine.
    fn take(&mut self, now: Instant) -> bool {
        let since = now.duration_since(self.at).as_secs_f64();
        self.left = (self.left + since * SOCKET_MESSAGES_PER_SECOND).min(SOCKET_BURST) - 1.0;
        self.at = now;
        self.left >= 0.0
    }
}

/// Serves one `/v1/gql/ws` socket: the GraphQL protocol, plus the connection rules above
/// (`connection_init` deadline, server pings, idle timeout, messages a second). `counted` counts a
/// message that may hold a document against its address's limit, as a request over HTTP is, and
/// says whether it is still within it.
pub async fn serve_socket(
    socket: axum::extract::ws::WebSocket,
    schema: super::ApiSchema,
    protocol: async_graphql_axum::GraphQLProtocol,
    counted: impl Fn() -> bool + Send + 'static,
) {
    use axum::extract::ws::{CloseFrame, Message};
    use futures_util::{SinkExt, StreamExt};

    let (mut out, input) = socket.split();
    let heard = Arc::new(Mutex::new(Instant::now()));
    let flooded = Arc::new(AtomicBool::new(false));
    let input = {
        let (heard, flooded) = (heard.clone(), flooded.clone());
        let mut allowance = Allowance {
            left: SOCKET_BURST,
            at: Instant::now(),
        };
        // Ends the stream, and with it the protocol, at the first message too many.
        input.take_while(move |msg| {
            let now = Instant::now();
            let fine = match msg {
                Ok(Message::Text(_) | Message::Binary(_)) => allowance.take(now) && counted(),
                Ok(_) => allowance.take(now),
                Err(_) => true,
            };
            if !fine {
                flooded.store(true, Ordering::Release);
            } else if msg.is_ok() {
                *heard.lock().unwrap_or_else(PoisonError::into_inner) = now;
            }
            std::future::ready(fine)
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
            () = &mut graphql => {
                break flooded
                    .load(Ordering::Acquire)
                    .then_some((1008, "too many messages"));
            }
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

/// What one `/v1/gql/ws` socket holds now.
#[derive(Default)]
struct Held {
    streams: usize,
    topics: usize,
}

/// Connection data for one `/v1/gql/ws` socket: marks requests as coming over the socket and
/// counts the subscription streams and the topics it holds. The topic limit is the socket's, as
/// on the event WebSocket, not each stream's.
#[derive(Default)]
pub struct SocketConnection {
    held: Arc<Mutex<Held>>,
}

/// Which limit of the socket a stream would pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotRefused {
    Streams,
    /// The topics the socket would hold.
    Topics(usize),
}

impl SocketConnection {
    /// Takes a stream's place for `topics` topics.
    pub(super) fn take_slot(&self, topics: usize) -> Result<StreamSlot, SlotRefused> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if held.streams >= MAX_SOCKET_SUBSCRIPTIONS {
            return Err(SlotRefused::Streams);
        }
        let together = held.topics.saturating_add(topics);
        if together > cyex_tv_hub::topics::MAX_TOPICS {
            return Err(SlotRefused::Topics(together));
        }
        held.streams += 1;
        held.topics = together;
        Ok(StreamSlot {
            held: self.held.clone(),
            topics,
        })
    }
}

/// One subscription stream's place in its connection's count, given back when the stream ends.
pub(super) struct StreamSlot {
    held: Arc<Mutex<Held>>,
    topics: usize,
}

impl Drop for StreamSlot {
    fn drop(&mut self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.streams -= 1;
        held.topics -= self.topics;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The fields of a root type in the schema.
    fn root_fields(name: &str) -> Vec<String> {
        use async_graphql::parser::parse_schema;
        use async_graphql::parser::types::{TypeKind, TypeSystemDefinition};
        let schema = parse_schema(super::super::sdl()).expect("the SDL");
        schema
            .definitions
            .into_iter()
            .find_map(|d| match d {
                TypeSystemDefinition::Type(t) if t.node.name.node == name => match t.node.kind {
                    TypeKind::Object(o) => Some(
                        o.fields
                            .into_iter()
                            .map(|f| f.node.name.node.to_string())
                            .collect(),
                    ),
                    _ => None,
                },
                _ => None,
            })
            .expect("the type")
    }

    #[test]
    fn an_app_held_to_its_scopes_gets_their_fields_and_no_other() {
        use cyex_tv_auth::{Via, app};
        let held = Caller {
            account_id: uuid::Uuid::nil(),
            owner: false,
            token_hash: [0; 32],
            kind: cyex_tv_db::sessions::SessionKind::App,
            via: Via::Bearer,
            app_client: Some(app::EXTENSION.id.to_owned()),
            app_scopes: app::granted(&(&app::EXTENSION).into(), None),
            only_scopes: true,
            issued_token: None,
            uploads_stopped: false,
        };
        let open = |parent: &str| {
            let fields = root_fields(parent);
            assert!(!fields.is_empty());
            fields
                .into_iter()
                .filter(|f| !refused(&held, parent, f))
                .collect::<Vec<_>>()
        };
        assert_eq!(open("Query"), ["myFavoriteEmotes"]);
        assert_eq!(open("Mutation"), ["changeFavoriteEmotes"]);
        assert!(open("User").is_empty());
        assert!(open("Subscription").is_empty());
        assert!(!refused(&held, "Query", "__typename"));
    }

    fn rooms<const N: usize>() -> [Room; N] {
        let together = Arc::new(Together::default());
        std::array::from_fn(|_| Room::among(together.clone()))
    }

    #[tokio::test]
    async fn an_answer_waits_for_room_until_someone_gives_theirs_back() {
        let [sent, gone, growing] = rooms();
        assert!(sent.take(500_000) && gone.take(400_000) && growing.take(SMALL_ANSWER));
        assert!(!growing.take(300_000));
        // Given back in part once it is built, and as a whole when its request is cancelled.
        let give_back = async {
            tokio::task::yield_now().await;
            sent.shrink(490_000);
            tokio::task::yield_now().await;
            drop(gone);
        };
        let (taken, ()) = tokio::join!(growing.take_later(300_000), give_back);
        assert!(taken);
        assert_eq!(growing.together.size.load(Ordering::Relaxed), 840_000);
        assert_eq!(growing.together.waiting.load(Ordering::Relaxed), 0);
        // One that is given up while it waits doesn't count as waiting any more.
        let wait = Duration::from_millis(20);
        let waited = tokio::time::timeout(wait, growing.take_later(200_000)).await;
        assert!(waited.is_err());
        assert_eq!(growing.together.waiting.load(Ordering::Relaxed), 0);
        assert_eq!(growing.size(), 350_000);
    }

    #[tokio::test]
    async fn answers_that_only_wait_for_each_other_dont_all_wait() {
        let [one, two] = rooms();
        assert!(one.take(500_000) && two.take(500_000));
        let second = async {
            tokio::task::yield_now().await;
            assert!(!two.take_later(10_000).await, "nobody could give room back");
            drop(two);
        };
        let (first, ()) = tokio::join!(one.take_later(10_000), second);
        assert!(first);
    }

    #[test]
    fn a_text_is_read_once_whatever_its_quotes() {
        // Block strings that nothing closes, each an empty string and the start of another.
        let text = format!("{{a(b:\"\"\"{}", "\n\\\"\"\"".repeat(200_000));
        let begun = std::time::Instant::now();
        shape(&text);
        assert!(begun.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_name_is_measured_outside_strings_and_comments() {
        for (text, name) in [
            ("{ abc: de }", 3),
            ("{ a(b: \"longer\") }", 1),
            ("{ a(b: \"\"\"longer\"\"\") }", 1),
            ("{ a # longer\n }", 1),
            ("{ a_1b2 }", 5),
        ] {
            assert_eq!(shape(text).name, name, "{text}");
        }
        assert_eq!(shape(""), Shape::default());
    }
}
