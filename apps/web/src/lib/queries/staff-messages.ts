// Messages staff write to chosen accounts (ADR 0123), and what shows of restrictions.
import { graphql } from '../gql';

export const SENT_MESSAGE_FIELDS = graphql(`
  fragment SentMessageFields on SentStaffMessage {
    id
    tone
    types
    title
    text
    showSender
    sentBy {
      id
      displayName
      avatar
    }
    createdAt
    withdrawnAt
    recipientCount
    seenCount
  }
`);

// Staff with users.messages_view: 50 at a time, the last one's id as `before`.
export const STAFF_MESSAGES = graphql(`
  query StaffMessages($before: String, $accountId: String) {
    staffMessages(before: $before, accountId: $accountId) {
      ...SentMessageFields
    }
  }
`);

export const STAFF_MESSAGE_RECIPIENTS = graphql(`
  query StaffMessageRecipients($id: String!) {
    staffMessageRecipients(id: $id) {
      account {
        id
        displayName
        avatar
      }
      seenAt
    }
  }
`);

export const SEND_STAFF_MESSAGE = graphql(`
  mutation SendStaffMessage($input: StaffMessageInput!) {
    sendStaffMessage(input: $input) {
      ...SentMessageFields
    }
  }
`);

export const WITHDRAW_STAFF_MESSAGE = graphql(`
  mutation WithdrawStaffMessage($id: String!) {
    withdrawStaffMessage(id: $id)
  }
`);

// What staff wrote to you that still shows as a banner or a pop-up.
export const MY_STAFF_MESSAGES = graphql(`
  query MyStaffMessages {
    myStaffMessages {
      id
      tone
      title
      text
      senderName
      open
      createdAt
    }
  }
`);

export const CLOSE_STAFF_MESSAGE = graphql(`
  mutation CloseStaffMessage($id: String!, $place: AnnouncementType!) {
    closeStaffMessage(id: $id, place: $place)
  }
`);

// Anyone: whether an account is restricted and whether that ends by itself. Null: it isn't.
export const PUBLIC_RESTRICTION = graphql(`
  query PublicRestriction($accountId: String!) {
    publicRestriction(accountId: $accountId) {
      wholeAccount
      temporary
    }
  }
`);

// Your own, with when each ends (null: indefinite).
export const MY_RESTRICTIONS = graphql(`
  query MyRestrictions {
    myRestrictions {
      kind
      endsAt
    }
  }
`);
