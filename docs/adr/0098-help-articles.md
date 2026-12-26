# 0098. Help as articles with a search

- Status: accepted (owner asked for it 2026/12/26)
- Date: 2026/12/26

## Context

`/help` was one long page of questions. The owner wants an article per question, a search page with many tags to find them, and pictures of the real site. Support is this page and email, answered by people.

## Decision

- **An article is data** in `apps/web/src/lib/help/articles.ts`: id, question, text and tags, in groups. `/help` searches them in the browser; `/help/<id>` is the article. Nothing is stored in the database, so a change to a feature and its article go out together.
- **Ids are addresses.** They stay once published. The old anchors (`/help#<id>`) lead to the article.
- **Pictures are taken by a script**, `apps/web/dev/e2e/help-pictures.mjs`, from the real pages against the dev mock's help scene, dark and light, into `apps/web/static/help`. `pictures.ts` says which article shows which. When a page in a picture changes, run the script again.
- **The scene** shows seryxx (Admin blue) and cyexbot (Subscriber pink), real emotes and badges, and no name paints.

## Consequences

- Every feature change updates its article, and its picture if the page looks different.
- The pictures add about 2.5 MB to the web image. A browser loads only the ones on the open article, in its own theme.
