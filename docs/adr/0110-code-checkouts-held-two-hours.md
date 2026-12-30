# 0110: A code with a checkout is held for two hours

- Status: accepted (the owner's request, 2026/12/30)
- Date: 2026/12/30
- Amends: ADR 0055 (how long a use is held, and what counts against a code's limit)

## Context

A trial code gives its days only once a checkout is finished (ADR 0055). The use was held for as long as the checkout stayed open, up to a day, and the website showed the checkout over its own page. The owner wants people to have 2 hours, to know until when the code is theirs, and to be able to come back by entering it again. A checkout nobody finishes must not use up the code, and a code with many uses must stay open to everyone else.

## Decision

**The hold.** A use is held until 2 hours after redeeming, or until the code's own deadline if that comes first. Entering the code again while it is held hands out the same checkout and does not move the time. `redeemCode` answers it in `checkout.heldUntil`.

**The checkout.** A Stripe checkout is made to expire with the hold, but no sooner than 31 minutes on, since Stripe takes no less than 30. Polar can't set or close this and no longer sells, so a Polar checkout keeps its own time, as before.

**Limits.** Each pending person holds one use. Others are kept from it until 10 minutes after the hold ends, in case a finish in the last moment is still on its way, or until the checkout is canceled or expires. Only a finished checkout counts as a use for the person. When a limit is reached by finished uses the answer is `code_used_up`; when it is reached only because of holds it is `code_held`.

**Once per person.** A code used by an account is used for every login that account ever had (the login history of ADR 0082), so unlinking a login or deleting the account doesn't open it again. The answer is `already_redeemed`.

**Many at once.** A trial's code is locked only while its use is held and while its checkout is stored. At most four requests wait for that lock at a time, so one popular code can't take the database connections of everything else.

**Lapsed holds.** A job runs every minute. It closes each lapsed checkout at Stripe, then lets go of the hold. If Stripe says the checkout was finished, the code stays reserved an hour at a time, up to four days from redeeming, until the webhook arrives. A trial promised not to renew has its renewal stopped then already, so a webhook that never comes can't lead to a charge. A checkout finished in time is always honoured.

**Website.** "Continue to checkout" opens Stripe in a new tab, with a normal link if the browser blocks it. The cyex.tv tab says that nothing is added yet and until when the code is held, and changes by itself once the checkout is finished.

## Consequences

- Additive API: the error code `code_held`, and `checkout.renews`, which tells whether the subscription goes on after the free days, so the page never announces a price to someone whose trial ends by itself.
- Turning a code or its batch off, or blocking the account, closes its open Stripe checkouts.
- A code with few uses can be out of others' reach for up to 2 hours and 10 minutes while someone decides.
- Close to a code's deadline the checkout can be open at Stripe for longer than the hold. The job closes it when the hold ends.
- A Polar checkout is held as long as Polar keeps it open.
