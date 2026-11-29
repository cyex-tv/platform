# 0042: One queue for private uploads, subscribers first, newest first

- Status: accepted (owner decisions of 2026/11/29)
- Date: 2026/11/29
- Amends: 0039 (the queues), 0024 (the queue order and the requeue)

## Context
The review page had a tab for private uploads apart from the public ones. A private upload still needs a public-listing decision (ADR 0039), so it shows correctly for viewers who blur or hide unlisted emotes. The owner also wants subscribers' uploads reviewed first, and the newest uploads on top.

## Decision

**Private uploads in the main queue**
- The website's review page has one queue for pending uploads, private or not ("Pending"), next to Personal use and Resolved; the Private uploads tab is gone. Private uploads keep their "Private" mark on the tile and get the same verdicts (Approve both, the listing, personal use, Reject).
- API, additive: `ReviewCounts.pending` counts every pending upload. `counts.public`, `counts.limited` and the tabs `PUBLIC` and `LIMITED` keep working with the same meaning and are deprecated (`PENDING` and `pending` replace them). `PENDING` already listed private uploads; nothing else changes in the API.
- The Personal use queue (approved emotes whose personal use waits, ADR 0039) stays: it is a second question about emotes already through the main queue, not a queue for private uploads.

**Order**
- Every tab lists uploads from **subscribers** first, then everyone else's. A subscriber is an account holding a role whose `personal_set_slots` role limit is set (ADR 0038: there is no subscription product yet; its fulfilment will assign that role). The migration adds `account_is_subscriber(account)`, the test `personal_set_capacity` makes. The subscriber key leads the order of every sort, for numbered and cursor pages alike.
- Within each group: upload time, **newest first** by default. New argument `reviewQueue(order: ReviewQueueOrder = NEWEST)` (`NEWEST`, `OLDEST`). For the time sorts (upload, review) `order` sets the direction unless `filter.descending` is given, which wins (old clients that send it get what they asked for). Name and uploader sorts stay A to Z unless `descending`.
- Clients sending nothing used to get oldest first; they now get newest first. That is the owner's call; the schema doesn't change shape.
- **Requeue (ADR 0024)** keeps its meaning: newest first lists uploads sent back to the queue after all the others in their group, so an undone approval still comes back last.
- `ReviewQueue.subscriberIds`: the account IDs of the page's uploaders who are subscribers. The website marks their tiles "Subscriber".
- The website's Order control reads Newest first / Oldest first and sends `order` (`descending` for the name sorts). Whoever may open the queue may change it.

## Consequences
- One place to work through new uploads; private ones are no longer forgotten in their own tab.
- A busy day of subscriber uploads can hold everyone else's back; reviewers can still search or filter by uploader.
- Every queue read checks each row's uploader's roles (`account_roles` is indexed by account); the queue's indexes no longer serve the order. Queue sizes make this cheap.
- Tests: `apps/api/tests/review_queue_flow.rs` (`subscribers_uploads_come_first`, the default order), `mod_flags_flow.rs` and `moderation_flow.rs` ask for `OLDEST` where they test order.
