# 0071: Emote aliases and name scripts

- Status: accepted (owner decisions of 2026/12/12: aliases like other emote platforms, a character rule for names, scripts switched per script by staff)
- Date: 2026/12/12
- Builds on: 0035 (set versions and deltas), 0040 (emote merge), 0069 (name clash check), 0070 (standing settings, the runtime settings pattern), 0010 (roles and permissions)

## Context
A set held each emote once, under one name (`PRIMARY KEY (set_id, emote_id)`). People want the same emote in a set under several names, and to add an emote under a name of their own straight away. Emote names were only checked for length, spaces and hidden characters, so emoji and other symbols went through. The owner wants a clear rule, and a way to switch off a script at runtime (for example when one is used for spam) without a release.

## Decision

### Slots
- A set member is a **slot**, named by `(set_id, name)`. The primary key of `emote_set_members` moves to `(set_id, name)` (the old `UNIQUE (set_id, name)` is dropped with it; names stay case-sensitive), and `(set_id, emote_id)` keeps an index. The same emote may hold several slots under different names, at most 25 in one set (`already_in_set` after that); each counts against the capacity.
- **Adding**: `addSetEmote` with no name adds the emote under its own name, as before. A name used by another emote in the set is `name_taken`; the same emote under the same name is `already_in_set` (as before). Restore, clone, the global set copy and imports carry the slot's name and skip a slot whose name is taken, as clone did.
- **Renaming and removing** name the slot: `updateSetEmote` and `removeSetEmote` take an optional `name`, the slot's current name. Without it, the emote's only slot is used, so existing clients (cyex deck, the extension) keep working; when the emote has several, the answer is the new error `member_ambiguous` ("This emote is in the set more than once; name the one to change.").
- **Emote merge** (ADR 0040) keeps dropping the source's slots in sets that hold the target, and moves the others, names kept.
- **Channel lists**: "used in" lists a channel once however many slots the emote has in its set (the newest slot's time and name); `emoteChannelUses` adds `aliases`, every name the emote has there.
- **Ordering**: member lists and their cursors order by added time, emote ID and then name. Old two-key set-emote cursors are refused (`bad_cursor`); a client starts from the first page again.

### Versions and deltas
- `emote_set_changes` gets `name` (the slot's name; for a rename the new one) and `old_name`. The member triggers diff slots: an old and a new row are the same slot when they share set and emote and either their name, or are the emote's only row in that set on both sides (a rename); unpaired rows are `removed` and `added`.
- `SetChanges` keeps its lists, now one entry per slot, and keeps `removedIds` (emotes whose last slot left). It adds `removedNames`: names no longer in the set (a slot removed, renamed away or hidden). A client that keeps a set by name deletes `removedNames` and upserts the rest by name. Rows without a name (a change of the emote itself, and rows from before this change) apply to every slot of their emote.

### Names
- The rule (`cyex_tv_shared::name_rules`, mirrored by the website's `nameProblem`): 1 to 100 characters, each a **letter** of a script (general category L whose script is a real one; for Common or Inherited characters the script extensions decide, so `ー` counts as Hiragana and Katakana, and modifier letters of no script are refused), a **decimal digit** of any script (Nd), a **combining mark** right after a letter or after a mark that follows one, or one of the **symbols** `_ - . : ; ! ? ' ( ) < > = + * & # ^ ~`. Everything else is refused: spaces, emoji and pictographs, other symbols and punctuation, control and hidden characters. Mixed scripts are fine.
- A name that reads as a Twitch cheer is refused too (`bad_name`): typed in chat it spends Bits. That is a number, in any case, after one of Twitch's cheer words (`Cheer500`; `name_rules::CHEER_PREFIXES`) or after any word that ends in `cheer`, as a channel's own cheers do (`bobrossCheer5000`).
- It applies to new names only: uploads, emote renames, names in a set (adding and renaming) and imports. Names already stored are not checked again. The database CHECK (`^\S{1,100}$`) stays as the backstop.
- Scripts come from the Unicode Script property: the `unicode-script` crate (MIT or Apache-2.0, Unicode 17) and the general category from `unicode-properties` (already in the tree). The website uses `\p{Script_Extensions=…}` classes.
- Errors: `bad_name` ("Emote names must be 1 to 100 characters." or "Names can use letters, digits and _ - . : ; ! ? ' ( ) < > = + * & # ^ ~."), checked first, then `name_script_off` ("Names in Arabic are switched off for now.").

### Switching scripts
- The switchable list has stable ids: latin, cyrillic, greek, armenian, georgian, hebrew, arabic, syriac, thaana, devanagari, bengali, gurmukhi, gujarati, oriya, tamil, telugu, kannada, malayalam, sinhala, thai, lao, tibetan, myanmar, khmer, ethiopic, mongolian, han, hiragana, katakana, bopomofo, hangul, and `other` for every script without its own entry. Ids never change meaning; new ones may be added (letters of a script that moves out of `other` then follow its own switch). They are per Unicode script, so they are finer than the review queue's `NameScript` (which classes whole names, e.g. any kana as Japanese) and are a separate list.
- A character counts for every entry its scripts map to and is refused only when all of them are off. Digits and marks of a switched off script are refused too (Arabic-Indic digits are Arabic); Common digits and the symbols never are.
- **Every script can be switched off, Latin included, as long as one stays on** (`bad_name_scripts` otherwise, also for unknown ids). No script is special: if Latin spam ever needed it, staff could switch it off for a while.
- One settings row, `name_settings` (`blocked_scripts`, `updated_at`, `updated_by`), cached like the standing settings (ADR 0070): 30 seconds per instance, dropped at once on a change here and through a `cache.forget` event (`names`) elsewhere, with the generation guard.
- GraphQL: `nameRules { scripts { id name sample enabled } symbols updatedAt updatedBy }` is public, so the website validates against the live list; `updatedBy` only for callers with the permission. `setNameScripts(blocked: [String!]!)` sets the whole list.
- Permission `names.settings` ("Tune name rules"), given to the built-in Admin role by the migration. Each change is audited as `names.scripts_changed` with the list before and after; saving the same list changes nothing.
- Website: an admin page under People (`/admin/names`) with a switch per script and a sample of each.

## Consequences
- Sets can hold one emote under several names; existing clients keep working as long as they don't meet an emote twice in one set, and get `member_ambiguous` instead of a wrong guess when they do.
- New names can't carry emoji or look-alike symbols; existing ones keep working.
- A switched off script blocks new names within moments everywhere (at most 30 seconds on an instance that misses the event).

## Addendum 2026/12/13: zero-width is the emote's own flag
Owner decision: zero-width belongs to the emote, never to a set. Until now a slot had its own copy (`emote_set_members.zero_width`), which anyone who edits the set could change.
- **Reads**: every place that reports a slot's zero-width (GraphQL `SetEmote.zeroWidth`, REST v1 set emotes, chat lookups, set deltas, the outputs cyex deck and the extension read) reports the emote's own `emotes.zero_width`. The member reads no longer select the slot column.
- **Writes**: `AddSetEmoteInput.zeroWidth` and `UpdateSetEmoteInput.zeroWidth` stay, so older clients don't break, and are ignored ("Ignored: zero-width is the emote's own flag."). An `updateSetEmote` without a `name` is a no-op that answers with the slot as it is (no event, no audit entry, no version bump). Restore, clone, the global set copy and imports no longer carry a per-slot value.
- **The column stays**: `emote_set_members.zero_width` (and `emote_deleted_members.zero_width`) is still written, with the emote's flag at the time, but never read. Dropping it would mean rewriting the member triggers for no gain; a later cleanup may drop it.
- **Versions**: the uploader sets the flag on upload and in the emote's edit form, staff in emote edit and moderation. Each of these updates the `emotes` row, and the `emotes_set_versions` trigger (`set_versions_emotes_changed`, which compares `zero_width`) already bumps every set holding the emote with an `emote` change row, so delta clients refetch it.
- **Website**: the zero-width switch is gone from the set editor; the names of an emote in a set are managed in one dialog ("Names in <set>").
