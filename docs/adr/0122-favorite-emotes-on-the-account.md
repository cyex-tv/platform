# 0122: Favorite emotes on the account

Date: 2027/01/02. Status: accepted (owner's request). Adds to 0021 and 0083; 0022 had favorites once and dropped them with the old website list.

## Decision

**The list.** Favorites are a feature of the browser extension only: the website has no heart and no list (the owner's decision; both were on the site for a few hours on 2027/01/02). They are kept with the account, so a person has them again after a reinstall and in every browser.

- A favorite is a key, `provider:id`, as the browser extension already writes it: `cyextv`, `7tv`, `bttv`, `ffz`, `twitch` or `kick`. A `cyextv` ID is the emote's Snowflake (digits); an old ULID is refused. Only keys are kept, no names or pictures, and other providers' IDs are never looked up.
- They are private: only the account itself reads or changes them. No editor, no staff page, nothing on the public profile, and no field of `User`.
- An API token made by staff (0091) acts as the account elsewhere, but not here: reading and changing favorites both answer `insufficient_scope`, before anything counts against a limit.
- `myFavoriteEmotes` reads them, `changeFavoriteEmotes(add, remove)` changes them: one transaction under the account's lock, with the session looked at again inside it. It happens as a whole or not at all. At most 200 keys per list and call (`too_many_keys`), 1.000 per account (`favorites_full`), anything else wrong is `bad_favorites`. Adding what is there and removing what isn't are fine and change nothing.
- `version` grows with every change to what the list shows and never goes down. It has a small table of its own, so a client asks for it alone and loads the keys only when it is another number.
- Changes have their own limit: 120 a minute per account, one per call and one more for every 50 keys. The website, other apps and the extension count apart.
- Restricted accounts keep their favorites. `exportMyData` has the stored keys, and erasing the account deletes both tables' rows by name, since the account row itself stays.

**Merged emotes (0040).** A merge doesn't rewrite anyone's list. Reading follows `merged_into`, which always names the last emote of a chain: the kept emote is listed once, at the place of the oldest. Removing it removes every stored key that became it, and adding an old ID stores the kept one. Accounts themselves can't be merged, so there is no rule for that.

So that clients notice, the version of every account that lists the merged emote goes up, found by an index on `cyextv` keys. This happens right after the merge's commit, in one short statement of its own that locks the rows in account order: inside the merge, everyone who has the emote would wait for its end to change their list. The merge reads the keys concerned (the emote's, and those of emotes merged into it before) and hands them to its caller. What this leaves open:

- For some milliseconds after the commit, a list shows the kept emote under its old version.
- A favorite added while the merge ran is covered. One whose own change commits in those same milliseconds can be missed and keeps its version until the list changes next.
- If the statement fails, it is tried once more and then logged as a warning. The merge stands; those lists keep their version until they change next. What they show is right either way, since reading follows the merge.

**The extension's sign-in.** A built-in app, `cyextv-extension`, signs in with a device code (0083), never with a redirect, and has one scope, `emotes.favorites`.

- It is **held to its scopes** (`only_scopes`): what they don't name is refused. That covers every other query, the ones all apps may run included, every other mutation, `User` fields, subscriptions, and every REST route that reads who is calling, but for signing out. Public REST reads don't look at the token and answer as they do for anyone. Every other app keeps what it had.
- The consent page has to send the scopes it showed, and the session keeps them, so a scope added later needs a new sign-in.
- Its access token lasts 24 hours instead of one. It reaches little, every request looks the session up, and a browser that sleeps and wakes would otherwise refresh at each start. Refresh tokens work as before.
- Signing it out leaves the account's console token (0029) alone.
- `GET /v1/auth/app/clients/{id}` says `onlyScopes`, so the pages can say what the app can really do.

**Developer apps** aren't offered the scope for now (`Scope.offered`): not when registering or changing an app, and not by staff.

**`POST /v1/auth/app/token`** counts under its own limit, 60 a minute per address, instead of sharing the 30 of all sign-in routes: devices poll it while they wait.

## Alternatives

- Storing names and pictures with the key: more personal data, and out of date as soon as a provider changes them.
- Raising the versions inside the merge: exact, but it holds a row of everyone who has the emote until the merge ends.
- Rewriting lists on a merge: writes to many accounts at once for something a read answers with one lookup.
- Giving the extension an ordinary app session: it would read the account's sets, channels and cosmetics, which favorites don't need.
