# 0081. Campaign rewards: free days at once, or a Polar trial

Amends [0056](0056-drop-windows-and-campaigns.md). Until now every campaign gave a Polar trial: the person opened a checkout, added a card and waited for the webhook, and an account that ever had subscription time was turned away. A thank-you for importing emotes shouldn't ask for a card.

## Decision

Each campaign picks its reward (`reward` on the campaign, chosen by staff):

- **Free days** (`subscription_days`, the default). The days are given the moment the campaign opens for an account: in the transaction of the import that brought an emote in, or of a trigger rule that fired. No checkout, no card, nothing renews. An account whose import came before the campaign started sees the offer and claims it with one click (`claimCampaignOffer` gives the days and answers the offer). The claim is marked `gift`. A gift that fails is logged and rolled back alone; the import carries on and the offer stays claimable.
- **Polar trial** (`subscription_trial`). As before: a trial checkout with a card on file, nothing charged during the trial, renewing only when the campaign's `auto_renew` was on at checkout. `claimCampaignOffer` answers the checkout to open; the webhook gives the days.

For both, one claim per account and campaign is the only rule of ours. Earlier subscriptions, trials, gifts and other campaigns don't count against an offer: people who come back for each event get each event's reward. Polar's own trial rules (its "prevent trial abuse" setting) still apply to Polar trials, and an account with a live Polar subscription can't open a trial checkout.

Days queue after the account's running time (`subscriptions::grant_campaign`), so they stack on a paid subscription without overlapping it; Polar renewals queue behind given time.

A trial checkout that finishes after the same campaign's days were given (staff switched the reward meanwhile) is refused and revoked at Polar, as a second checkout of a claimed campaign was before.

The running campaigns became free days when this shipped.

## Not now

A minimum number of imported emotes, or more days for more emotes. Either is a trigger rule condition (ADR 0060) and can be added when abuse shows up.
