# 0123: Staff messages, visible restrictions, and channels by role

Date: 2027/01/02. Status: accepted (owner's request). Adds to 0010 and 0017.

## Messages to accounts

Staff can write to 1 to 100 accounts at once, for example to warn someone. The sender picks where it shows, one or more of: the inbox (a notification of kind `staff.message`, which can't be turned off), a banner under the header, and a pop-up the next time the site opens.

- **Three permissions, none part of another:** `users.message` sends, `users.messages_view` reads what was sent, to whom, who has seen it and who wrote it, `users.messages_withdraw` takes one back. The built-in Admin role gets all three.
- **Seniority holds, as for every staff action on a person (0010):** a message goes only to accounts below the sender's highest role (or to themselves), never to an owner from anyone but an owner. Someone else's message can be taken back only by staff above its author.
- **The sender is named only when they say so.** Otherwise the message comes from cyex.tv, and nothing the recipient can read names anyone: not the message, the notification or the data export. Staff with `users.messages_view` always see who it was. A sender can only give their own name, never someone else's.
- Plain text, up to 1.000 characters with an 80 character title. No links are made from it.
- 60 messages an hour per sender, counted under a lock on the sender's row, so sending many at once doesn't get around it. If one account no longer exists, nobody gets the message.
- Withdrawing takes it out of every inbox, banner and pop-up. Staff still see it, with who had seen it.
- Reading and closing your own messages is for the website's session only; apps and tokens are refused.
- Sends and withdrawals are audited without the text or the recipients: the message has those, and it has to go when an account is erased, while audit rows stay. Erasing an account deletes its messages, and a message nobody else got with them.

## Restrictions

- **Anyone** reads that an account is restricted, and whether that is temporary or indefinite (`publicRestriction`). Never what for, why or until when. If one of several has no end, it is indefinite. A restriction on the whole account decides alone; such a profile shows nothing else, as before.
- **The person** reads what is restricted and until when, with a countdown (`myRestrictions`, website only). The reason stays in the inbox, where it was.
- Someone whose whole account is restricted can't sign in to read that. A browser that comes back from Twitch or Kick is sent to the sign-in page with the end time in the address, after the login was proven; other clients get the 403 as before. The page only takes a date or the word `indefinite` from the address.

## Channels of an emote

`emoteChannels` and `emoteChannelUses` are sorted by the most senior role the account shows publicly, a running subscription counting as the Subscriber role, then by the most recently added. It is worked out at every read, so it follows a role or subscription that ends. The ranks are worked out once per request for everyone with a visible role, and joined, so the cost grows with the channels of the emote and not with a lookup for each. Hidden and invisible roles move nobody, or the order would tell on them. Restricted whole accounts are left out, as before; other restrictions change nothing here.

## Alternatives

- Reusing site announcements with a list of accounts: those are public and cached, and carry one wording for everyone.
- Showing the kind or the end date publicly: more than others need, and a pillory.
- Storing a rank on each channel: a write to many rows whenever a role changes, for a sort over at most the channels of one emote.
