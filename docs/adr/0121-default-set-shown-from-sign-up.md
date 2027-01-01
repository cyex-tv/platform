# 0121: The default set is active from sign-up

Date: 2027/01/01. Status: accepted (owner's request). Changes 0017.

- An account's **first channel** starts with the account's default set active, at sign-up or when the first streaming login is linked later. A second channel follows the first, as before.
- A channel that exists is never touched by signing in again, so someone who shows no set on purpose keeps that. A default set staff made private is never made active.
- Migration `20270404000109` does the same once for accounts that never picked a set: no channel shows one or has its own set or schedule, and neither the audit log nor a notification says that one was picked, cleared or taken off.
