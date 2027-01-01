# 0114: Subscriber steps are given when they launch

- Status: proposed
- Date: 2027/01/01
- Amends: 0050 (when rewards are given), 0102 (the two daily runs)

## Context

A scheduled step was launched by the first daily run after its time. The January paints, set for 00:01, came at 01:00, and until then the subscription page showed nothing. The owner: "make sure those are updated instantly the moment they go live or are scheduled to".

## Decision

**A step is open from its launch time on**, whether or not the worker has marked it launched yet. The subscription page lists it from that second, and someone who subscribes then gets it with the payment.

**The worker gives it right away.** Every 5 seconds it looks for a step that has just launched, by its time or by "Launch now", and queues a run of that step alone (trigger `LAUNCH`). Steps due together get one run each. A run that fails isn't repeated in a loop: a launched step is left to the next daily run, one that couldn't be launched is tried again after 10 minutes.

**An open subscription page follows by itself.** `mySubscriberProgress.changesInSeconds` says when the lists change next, if that is within a day, and the page asks again then. It is a duration, so a wrong clock on someone's device doesn't matter. It tells subscribers that something starts or ends, never what.

## Consequences

- The runs at 01:00 and 13:00 stay. They give a new month's step to whoever reached it, what was added to a live step, and what a launch run missed.
- Scheduling or launching needs no new permission: both already led to giving.
- New enum value `LAUNCH` in `SubscriberRunTrigger` and a new nullable field; nothing else changes in the API.
