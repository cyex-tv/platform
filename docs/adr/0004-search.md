# 0004: Search

- Status: accepted
- Date: 2026/11/16

## Context
Emote search is mostly short-name prefix and fuzzy matching, plus tags, filters and popularity. A separate engine (Meilisearch, Typesense) means another service, a sync pipeline and backups.

## Decision
- v1 uses Postgres:
  - `pg_trgm` GIN index on `lower(name)` for fuzzy and prefix matching;
  - full text on tags;
  - filters as plain columns;
  - ranking by a `popularity` column, the number of channels using the emote, refreshed on a schedule.
- Only `approved`, listed emotes are searchable.
- **Move to Typesense or Meilisearch** when one of these is true:
  - p95 search latency is over 150 ms at normal load;
  - search uses over 30 % of database CPU;
  - typo tolerance or relevance needs exceed what trigrams give.
  
  Search goes behind a trait in `crates/db`, so swapping the engine doesn't touch handlers.

## Consequences
- No extra service in v1.
- Relevance is simpler than a dedicated engine.

## Amendment (security review, 2026/11/20)
- Every emote search shares one visibility rule, `search::LISTED_EMOTE` (ADR 0020 amendment).
- A text without three letters or digits in a row (`ab`, `o_o`, `:)`, an emoji) has no trigram, so no index could find it inside a name: such searches match the start of a name (or of a tag, a word or the initials in the header search; of a login or name for accounts), in the page and in the count (`emotes_name_prefix`).
- Tags are NFC-normalised before they are stored or searched for, and may hold combining marks (`\p{M}`) as well as letters, digits, `-` and `_` (`text::normalize_tag`, `text::is_tag_char`); the website's tag field uses the same rule, so a tag it accepts is one the API stores.
