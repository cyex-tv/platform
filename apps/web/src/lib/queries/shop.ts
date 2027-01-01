// GraphQL operations: shop. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// The shop, redeem codes and orders (ADR 0016).

export const SHOP_ITEM_FIELDS = graphql(`
  fragment ShopItemFields on ShopItem {
    id
    name
    description
    priceCents
    currency
    polarProductId
    badges {
      ...BadgeFields
    }
    paints {
      ...PaintFields
    }
    subscriptionDays
    activeFrom
    activeTo
    stockLimit
    stockLeft
    visible
    sortOrder
    available
    owned
    deleted
  }
`);

export const SHOP_ITEMS = graphql(`
  query ShopItems($all: Boolean) {
    shopItems(all: $all) {
      ...ShopItemFields
    }
  }
`);

// How staff laid out the shop page (ADR 0119); null until they saved a layout.
export const SHOP_LAYOUT_FIELDS = graphql(`
  fragment ShopLayoutFields on ShopLayout {
    version
    rest
    rows {
      height
      blocks {
        width
        columns
        itemIds
      }
    }
  }
`);

export const SHOP_LAYOUT = graphql(`
  query ShopLayout($all: Boolean) {
    shopLayout(all: $all) {
      ...ShopLayoutFields
    }
  }
`);

export const SAVE_SHOP_LAYOUT = graphql(`
  mutation SaveShopLayout($input: ShopLayoutInput!) {
    saveShopLayout(input: $input) {
      ...ShopLayoutFields
    }
  }
`);

export const SHOP_ITEM = graphql(`
  query ShopItem($id: String!) {
    shopItem(id: $id) {
      ...ShopItemFields
    }
  }
`);

// The pause switch and the shop banner (ADR 0076).

export const SHOP_BANNER_FIELDS = graphql(`
  fragment ShopBannerFields on ShopBanner {
    text
    linkUrl
    tone
    version
    enabled
    startsAt
    endsAt
  }
`);

export const SHOP_STATUS = graphql(`
  query ShopStatus {
    shopStatus {
      paused
      banner {
        ...ShopBannerFields
      }
    }
  }
`);

export const SHOP_SETTINGS_FIELDS = graphql(`
  fragment ShopSettingsFields on ShopSettings {
    paused
    pausedAt
    banner {
      ...ShopBannerFields
    }
    bannerLive
    updatedAt
    updatedBy {
      id
      displayName
    }
  }
`);

export const SHOP_SETTINGS = graphql(`
  query ShopSettings {
    shopSettings {
      ...ShopSettingsFields
    }
  }
`);

export const SET_SHOP_PAUSED = graphql(`
  mutation SetShopPaused($paused: Boolean!) {
    setShopPaused(paused: $paused) {
      ...ShopSettingsFields
    }
  }
`);

export const SET_SHOP_BANNER = graphql(`
  mutation SetShopBanner($input: ShopBannerInput) {
    setShopBanner(input: $input) {
      ...ShopSettingsFields
    }
  }
`);

export const ORDER_FIELDS = graphql(`
  fragment OrderFields on Order {
    id
    buyer {
      id
      displayName
      avatar
    }
    recipient {
      id
      displayName
      avatar
    }
    gift
    itemId
    itemName
    status
    amountCents
    currency
    paidTotalCents
    paidCurrency
    refundReason
    createdAt
    paidAt
    refundedAt
    failedAt
    cart
    soldOut
    lines {
      id
      itemId
      itemName
      amountCents
      status
      unfulfilledReason
      refundReason
      refundedAt
      gift
      recipient {
        id
        displayName
        avatar
      }
    }
  }
`);

export const START_CHECKOUT = graphql(`
  mutation StartCheckout($itemId: String!, $recipient: RecipientInput, $idempotencyKey: String) {
    startCheckout(itemId: $itemId, recipient: $recipient, idempotencyKey: $idempotencyKey) {
      order {
        ...OrderFields
      }
      transactionId
      checkoutUrl
      environment
      provider
    }
  }
`);

/** Several items in one payment (the cart), each for yourself or a gift (`recipientId`): the same answer as startCheckout. */
export const START_CART_CHECKOUT = graphql(`
  mutation StartCartCheckout($lines: [CartLineInput!]!, $idempotencyKey: String) {
    startCartCheckout(lines: $lines, idempotencyKey: $idempotencyKey) {
      order {
        ...OrderFields
      }
      transactionId
      checkoutUrl
      environment
      provider
    }
  }
`);

/** Whether each gift line of the cart can be paid for: the recipient can get gifts, and doesn't own the item yet. */
export const CART_GIFT_CHECK = graphql(`
  query CartGiftCheck($lines: [CartLineInput!]!) {
    cartGiftCheck(lines: $lines) {
      itemId
      recipientId
      canReceive
      owned
      recipient {
        id
        displayName
        avatar
      }
    }
  }
`);

export const ORDER = graphql(`
  query Order($id: String!) {
    order(id: $id) {
      ...OrderFields
    }
  }
`);

export const MY_ORDERS = graphql(`
  query MyOrders($page: Int, $perPage: Int) {
    myOrders(page: $page, perPage: $perPage) {
      total
      items {
        ...OrderFields
      }
    }
  }
`);

export const REDEEM_CODE = graphql(`
  mutation RedeemCode($code: String!, $idempotencyKey: String) {
    redeemCode(code: $code, idempotencyKey: $idempotencyKey) {
      name
      badges {
        ...BadgeFields
      }
      paints {
        ...PaintFields
      }
      subscriptionDays
      subscriptionEndsAt
      checkout {
        transactionId
        checkoutUrl
        environment
        heldUntil
        renews
        provider
        plan
        freeUntil
        replaces
      }
    }
  }
`);

export const CREATE_SHOP_ITEM = graphql(`
  mutation CreateShopItem($input: ShopItemInput!) {
    createShopItem(input: $input) {
      ...ShopItemFields
    }
  }
`);

export const UPDATE_SHOP_ITEM = graphql(`
  mutation UpdateShopItem($id: String!, $input: ShopItemInput!) {
    updateShopItem(id: $id, input: $input) {
      ...ShopItemFields
    }
  }
`);

export const DELETE_SHOP_ITEM = graphql(`
  mutation DeleteShopItem($id: String!) {
    deleteShopItem(id: $id)
  }
`);

export const ARRANGE_SHOP_ITEMS = graphql(`
  mutation ArrangeShopItems($ids: [String!]!) {
    arrangeShopItems(ids: $ids) {
      ...ShopItemFields
    }
  }
`);

export const ADMIN_ORDERS = graphql(`
  query AdminOrders($status: OrderStatus, $accountId: String, $itemId: String, $page: Int, $perPage: Int) {
    orders(status: $status, accountId: $accountId, itemId: $itemId, page: $page, perPage: $perPage) {
      total
      items {
        ...OrderFields
        provider
        providerTransactionId
        refundRejectedAt
      }
    }
  }
`);

export const REFUND_ORDER = graphql(`
  mutation RefundOrder($id: String!, $reason: String!) {
    refundOrder(id: $id, reason: $reason) {
      ...OrderFields
      provider
      providerTransactionId
      refundRejectedAt
    }
  }
`);

/** Refunds one line of a cart order (shop.refund). */
export const REFUND_ORDER_LINE = graphql(`
  mutation RefundOrderLine($orderId: String!, $lineId: String!, $reason: String!) {
    refundOrderLine(orderId: $orderId, lineId: $lineId, reason: $reason) {
      ...OrderFields
      provider
      providerTransactionId
      refundRejectedAt
    }
  }
`);

export const CODE_BATCH_FIELDS = graphql(`
  fragment CodeBatchFields on CodeBatch {
    id
    name
    prefix
    itemId
    itemName
    badgeIds
    paintIds
    eventIds
    codeCount
    usesPerCode
    redemptions
    expiresAt
    disabledAt
    createdBy {
      id
      displayName
    }
    createdAt
    custom
    customCode
    codeLength
    maxUses
    perAccountLimit
    startsAt
    note
    subscriptionDays
    skipCheckout
    autoRenew
    pending
    disabledCodes
    status
  }
`);

export const CODE_BATCHES = graphql(`
  query CodeBatches($page: Int, $perPage: Int) {
    codeBatches(page: $page, perPage: $perPage) {
      total
      items {
        ...CodeBatchFields
      }
    }
  }
`);

export const CREATE_CODE_BATCH = graphql(`
  mutation CreateCodeBatch($input: CodeBatchInput!) {
    createCodeBatch(input: $input) {
      batch {
        ...CodeBatchFields
      }
      codes
      revealable
    }
  }
`);

export const DISABLE_CODE_BATCH = graphql(`
  mutation DisableCodeBatch($id: String!) {
    disableCodeBatch(id: $id) {
      ...CodeBatchFields
    }
  }
`);

/** Deletes a disabled batch with its codes and its redemption list (codes.delete, ADR 0107). What it gave stays. */
export const DELETE_CODE_BATCH = graphql(`
  mutation DeleteCodeBatch($id: String!) {
    deleteCodeBatch(id: $id)
  }
`);

export const ENABLE_CODE_BATCH = graphql(`
  mutation EnableCodeBatch($id: String!) {
    enableCodeBatch(id: $id) {
      ...CodeBatchFields
    }
  }
`);

export const CODE_BATCH = graphql(`
  query CodeBatch($id: String!) {
    codeBatch(id: $id) {
      ...CodeBatchFields
    }
  }
`);

export const REDEEM_CODES = graphql(`
  query RedeemCodes($batchId: String!, $page: Int, $perPage: Int) {
    redeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {
      total
      items {
        id
        hint
        uses
        pending
        disabledAt
        createdAt
        revealable
      }
    }
  }
`);

/** A page of a batch's codes in full (codes.reveal, ADR 0059): null for codes that weren't kept. Audited. */
export const REVEAL_REDEEM_CODES = graphql(`
  mutation RevealRedeemCodes($batchId: String!, $page: Int, $perPage: Int) {
    revealRedeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {
      total
      items {
        id
        hint
        code
      }
    }
  }
`);

export const SET_REDEEM_CODE_DISABLED = graphql(`
  mutation SetRedeemCodeDisabled($id: String!, $disabled: Boolean!) {
    setRedeemCodeDisabled(id: $id, disabled: $disabled) {
      id
      hint
      uses
      pending
      disabledAt
      createdAt
      revealable
    }
  }
`);

export const CODE_REDEMPTIONS = graphql(`
  query CodeRedemptions($batchId: String!, $page: Int, $perPage: Int) {
    codeRedemptions(batchId: $batchId, page: $page, perPage: $perPage) {
      total
      items {
        codeId
        codeHint
        account {
          id
          displayName
          avatar
        }
        status
        redeemedAt
        completedAt
        heldUntil
      }
    }
  }
`);

export const SHOP_COUNTS = graphql(`
  query ShopCounts($items: Boolean!, $orders: Boolean!, $codes: Boolean!) {
    shopItems(all: true) @include(if: $items) {
      id
    }
    orders(page: 1, perPage: 1) @include(if: $orders) {
      total
    }
    codeBatches(page: 1, perPage: 1) @include(if: $codes) {
      total
    }
  }
`);

export const SUBSCRIPTION_FIELDS = graphql(`
  fragment SubscriptionFields on SubscriptionBilling {
    available
    state
    paidUntil
    renewsAt
    canManage
    trial
  }
`);

export const SUBSCRIPTION_PORTAL = graphql(`
  mutation SubscriptionPortal {
    subscriptionPortal
  }
`);

export const ACCOUNT_SUBSCRIPTION_BILLING = graphql(`
  query AccountSubscriptionBilling($accountId: String!) {
    accountSubscriptionBilling(accountId: $accountId) {
      ...SubscriptionFields
    }
  }
`);
