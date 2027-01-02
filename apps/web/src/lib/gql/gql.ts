/* eslint-disable */
import * as types from './graphql';



/**
 * Map of all GraphQL operations in the project.
 *
 * This map has several performance disadvantages:
 * 1. It is not tree-shakeable, so it will include all operations in the project.
 * 2. It is not minifiable, so the string of a GraphQL query will be multiple times inside the bundle.
 * 3. It does not support dead code elimination, so it will add unused operations.
 *
 * Therefore it is highly recommended to use the babel or swc plugin for production.
 * Learn more about it here: https://the-guild.dev/graphql/codegen/plugins/presets/preset-client#reducing-bundle-size
 */
type Documents = {
    "\n  fragment StudioPaintFields on Paint {\n    id\n    name\n    kind\n    angle\n    repeat\n    shape\n    color\n    stops {\n      at\n      color\n    }\n    shadows {\n      x\n      y\n      radius\n      color\n    }\n    image {\n      id\n      host\n      ready\n      width\n      height\n      animated\n      files {\n        name\n        format\n        scale\n        width\n        height\n        isStatic\n      }\n    }\n    updatedAt\n  }\n": typeof types.StudioPaintFieldsFragmentDoc,
    "\n  query StudioPaints {\n    cosmetics {\n      paints {\n        ...StudioPaintFields\n      }\n    }\n  }\n": typeof types.StudioPaintsDocument,
    "\n  mutation StudioCreatePaint($input: PaintInput!) {\n    createPaint(input: $input) {\n      ...StudioPaintFields\n    }\n  }\n": typeof types.StudioCreatePaintDocument,
    "\n  mutation StudioUpdatePaint($id: String!, $input: PaintInput!) {\n    updatePaint(id: $id, input: $input) {\n      ...StudioPaintFields\n    }\n  }\n": typeof types.StudioUpdatePaintDocument,
    "\n  query StudioCosmeticImage($id: String!) {\n    cosmeticImage(id: $id) {\n      id\n      host\n      ready\n      width\n      height\n      animated\n      files {\n        name\n        format\n        scale\n        width\n        height\n        isStatic\n      }\n    }\n  }\n": typeof types.StudioCosmeticImageDocument,
    "\n  query StudioHistory {\n    paintStudioHistory\n  }\n": typeof types.StudioHistoryDocument,
    "\n  mutation StudioSaveHistory($history: String!) {\n    savePaintStudioHistory(history: $history)\n  }\n": typeof types.StudioSaveHistoryDocument,
    "\n  mutation SetDisplayPlatform($platform: Platform!) {\n    setDisplayPlatform(platform: $platform) {\n      id\n      displayPlatform\n    }\n  }\n": typeof types.SetDisplayPlatformDocument,
    "\n  mutation SignOutEverywhere {\n    signOutEverywhere\n  }\n": typeof types.SignOutEverywhereDocument,
    "\n  mutation Unlink($platform: Platform!) {\n    unlinkIdentity(platform: $platform) {\n      id\n    }\n  }\n": typeof types.UnlinkDocument,
    "\n  query MyNotifications {\n    myNotifications {\n      id\n      kind\n      payload\n      createdAt\n      read\n    }\n  }\n": typeof types.MyNotificationsDocument,
    "\n  query NoteEmotes($ids: [ID!]!) {\n    emotes(ids: $ids) {\n      id\n      host\n      animated\n      processing\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n  }\n": typeof types.NoteEmotesDocument,
    "\n  mutation MarkRead($ids: [String!]) {\n    markNotificationsRead(ids: $ids)\n  }\n": typeof types.MarkReadDocument,
    "\n  query UnreadCount {\n    unreadNotificationCount\n  }\n": typeof types.UnreadCountDocument,
    "\n  query MySessions {\n    mySessions {\n      id\n      kind\n      device\n      createdAt\n      lastSeenAt\n      expiresAt\n      current\n    }\n  }\n": typeof types.MySessionsDocument,
    "\n  query MyConsoleToken {\n    myConsoleToken {\n      id\n      createdAt\n      expiresAt\n    }\n  }\n": typeof types.MyConsoleTokenDocument,
    "\n  mutation RevokeSession($id: String!) {\n    revokeSession(id: $id)\n  }\n": typeof types.RevokeSessionDocument,
    "\n  mutation RevokeOtherSessions {\n    revokeOtherSessions\n  }\n": typeof types.RevokeOtherSessionsDocument,
    "\n  mutation ExportMyData {\n    exportMyData\n  }\n": typeof types.ExportMyDataDocument,
    "\n  mutation DeleteAccount($confirm: String!) {\n    deleteAccount(confirm: $confirm)\n  }\n": typeof types.DeleteAccountDocument,
    "\n  query PendingDeletion {\n    pendingDeletion {\n      requestedAt\n      eraseAfter\n      displayName\n      avatar\n    }\n  }\n": typeof types.PendingDeletionDocument,
    "\n  mutation RestoreAccount {\n    restoreAccount\n  }\n": typeof types.RestoreAccountDocument,
    "\n  query MyRoles {\n    me {\n      id\n      roles {\n        id\n        name\n        public\n        invisible\n        color\n      }\n    }\n  }\n": typeof types.MyRolesDocument,
    "\n  query Me {\n    me {\n      id\n      createdAt\n      permissions\n      displayPlatform\n      importPromptSeen\n      subscribed\n      bugReportsBlocked\n      avatar\n      setSlots {\n        unlocked\n        max\n        step\n        next\n        nextAt\n      }\n      identities {\n        platform\n        platformUserId\n        login\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.MeDocument,
    "\n  query AccountActivity($accountId: String!, $before: String, $limit: Int, $filter: ActivityFilter) {\n    accountActivityPage(accountId: $accountId, before: $before, limit: $limit, filter: $filter) {\n      entries {\n        id\n        kind\n        actor {\n          id\n          displayName\n          avatar\n        }\n        editor {\n          id\n          displayName\n          avatar\n        }\n        set {\n          id\n          name\n        }\n        emote {\n          id\n          name\n          host\n          files {\n            name\n            width\n            height\n            isStatic\n          }\n        }\n        fromName\n        toName\n        badge {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        paint {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        font {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        createdAt\n      }\n      next\n    }\n  }\n": typeof types.AccountActivityDocument,
    "\n  query EmoteActivity($emoteId: String!, $before: String, $limit: Int, $actorId: String) {\n    emoteActivityPage(emoteId: $emoteId, before: $before, limit: $limit, actorId: $actorId) {\n      entries {\n        id\n        kind\n        actor {\n          id\n          displayName\n          avatar\n        }\n        set {\n          id\n          name\n        }\n        emote {\n          id\n          name\n          host\n          files {\n            name\n            width\n            height\n            isStatic\n          }\n        }\n        fromName\n        toName\n        badge {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        paint {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        createdAt\n      }\n      next\n    }\n  }\n": typeof types.EmoteActivityDocument,
    "\n  fragment AdminEventRow on EmoteEvent {\n    id\n    slug\n    title\n    description\n    state\n    claimFrom\n    claimUntil\n    claimRoleId\n    claimRoleName\n    claimOpen\n    holderCount\n    createdAt\n    updatedAt\n    set {\n      id\n      name\n      capacity\n      slotsUsed\n    }\n    banner {\n      ...CosmeticImageFields\n    }\n    badges {\n      id\n      name\n    }\n    paints {\n      id\n      name\n    }\n  }\n": typeof types.AdminEventRowFragmentDoc,
    "\n  fragment AdminEventFields on EmoteEvent {\n    ...AdminEventRow\n    set {\n      emotes {\n        name\n        emote {\n          id\n          name\n        }\n      }\n    }\n  }\n": typeof types.AdminEventFieldsFragmentDoc,
    "\n  query AdminEvents($state: EventState) {\n    events(state: $state) {\n      ...AdminEventRow\n    }\n  }\n": typeof types.AdminEventsDocument,
    "\n  query AdminEvent($slug: String!) {\n    event(slug: $slug) {\n      ...AdminEventFields\n    }\n  }\n": typeof types.AdminEventDocument,
    "\n  mutation CreateEvent($input: CreateEvent!) {\n    createEvent(input: $input) {\n      ...AdminEventFields\n    }\n  }\n": typeof types.CreateEventDocument,
    "\n  mutation UpdateEvent($id: String!, $input: UpdateEvent!) {\n    updateEvent(id: $id, input: $input) {\n      ...AdminEventFields\n    }\n  }\n": typeof types.UpdateEventDocument,
    "\n  mutation DeleteEvent($id: String!) {\n    deleteEvent(id: $id)\n  }\n": typeof types.DeleteEventDocument,
    "\n  mutation GrantEventSet($eventId: String!, $accountId: String!, $reason: String) {\n    grantEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)\n  }\n": typeof types.GrantEventSetDocument,
    "\n  mutation GrantEventSetList($eventId: String!, $input: EventListGrant!) {\n    grantEventSetList(eventId: $eventId, input: $input) {\n      granted\n      already\n      notFound\n      refused\n    }\n  }\n": typeof types.GrantEventSetListDocument,
    "\n  mutation RevokeEventSet($eventId: String!, $accountId: String!, $reason: String) {\n    revokeEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)\n  }\n": typeof types.RevokeEventSetDocument,
    "\n  mutation RevokeEventEverything($eventId: String!, $accountId: String!, $reason: String) {\n    revokeEventEverything(eventId: $eventId, accountId: $accountId, reason: $reason) {\n      set\n      badgeIds\n      paintIds\n    }\n  }\n": typeof types.RevokeEventEverythingDocument,
    "\n  query EventHolders($eventId: String!, $search: String, $page: Int, $perPage: Int) {\n    eventHolders(eventId: $eventId, search: $search, page: $page, perPage: $perPage) {\n      total\n      items {\n        account {\n          id\n          displayName\n        }\n        source\n        reason\n        grantedBy {\n          id\n          displayName\n        }\n        grantedAt\n        badgeIds\n        paintIds\n      }\n    }\n  }\n": typeof types.EventHoldersDocument,
    "\n  fragment EventGiftGoalFields on EventGiftGoal {\n    id\n    eventId\n    giftsNeeded\n    countsFrom\n    countsUntil\n    note\n    reached\n    createdAt\n    updatedAt\n    items {\n      kind\n      id\n      name\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n    }\n  }\n": typeof types.EventGiftGoalFieldsFragmentDoc,
    "\n  query EventGiftGoals($eventId: String!) {\n    eventGiftGoals(eventId: $eventId) {\n      ...EventGiftGoalFields\n    }\n  }\n": typeof types.EventGiftGoalsDocument,
    "\n  mutation CreateEventGiftGoal($eventId: String!, $input: EventGiftGoalInput!) {\n    createEventGiftGoal(eventId: $eventId, input: $input) {\n      ...EventGiftGoalFields\n    }\n  }\n": typeof types.CreateEventGiftGoalDocument,
    "\n  mutation UpdateEventGiftGoal($id: String!, $input: EventGiftGoalInput!) {\n    updateEventGiftGoal(id: $id, input: $input) {\n      ...EventGiftGoalFields\n    }\n  }\n": typeof types.UpdateEventGiftGoalDocument,
    "\n  mutation DeleteEventGiftGoal($id: String!) {\n    deleteEventGiftGoal(id: $id)\n  }\n": typeof types.DeleteEventGiftGoalDocument,
    "\n  query User($platform: Platform!, $login: String!) {\n    channelByLogin(platform: $platform, login: $login) {\n      platform\n      platformChannelId\n      login\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.UserDocument,
    "\n  query UserDetails($accountId: String!, $status: Boolean!, $roles: Boolean!) {\n    accountStatus(accountId: $accountId) @include(if: $status) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n    accountRoles(accountId: $accountId) @include(if: $roles) {\n      ...RoleFields\n    }\n  }\n": typeof types.UserDetailsDocument,
    "\n  query AccountPermissions($accountId: String!) {\n    accountPermissions(accountId: $accountId) {\n      permission\n      granted\n      effect\n      roleId\n      roleName\n      owner\n    }\n  }\n": typeof types.AccountPermissionsDocument,
    "\n  query AllRoles {\n    roles {\n      ...RoleFields\n    }\n  }\n": typeof types.AllRolesDocument,
    "\n  mutation PlaceRestriction($accountId: String!, $input: RestrictionInput!) {\n    placeRestriction(accountId: $accountId, input: $input) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n  }\n": typeof types.PlaceRestrictionDocument,
    "\n  mutation LiftRestriction($accountId: String!, $kind: RestrictionKind!, $reason: String) {\n    liftRestriction(accountId: $accountId, kind: $kind, reason: $reason) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n  }\n": typeof types.LiftRestrictionDocument,
    "\n  query AccountRestrictions($accountId: String!) {\n    accountRestrictions(accountId: $accountId) {\n      id\n      kind\n      reason\n      endsAt\n      createdBy\n      createdAt\n      liftedAt\n      liftedBy\n      active\n    }\n  }\n": typeof types.AccountRestrictionsDocument,
    "\n  mutation AssignRole($accountId: String!, $roleId: String!) {\n    assignRole(accountId: $accountId, roleId: $roleId)\n  }\n": typeof types.AssignRoleDocument,
    "\n  mutation UnassignRole($accountId: String!, $roleId: String!) {\n    unassignRole(accountId: $accountId, roleId: $roleId)\n  }\n": typeof types.UnassignRoleDocument,
    "\n  mutation StartAvifBackfill {\n    startAvifBackfill\n  }\n": typeof types.StartAvifBackfillDocument,
    "\n  query Audit(\n    $targetKind: String\n    $targetId: String\n    $actorId: String\n    $action: String\n    $actions: [String!]\n    $since: String\n    $until: String\n    $before: String\n    $limit: Int\n  ) {\n    auditLog(\n      targetKind: $targetKind\n      targetId: $targetId\n      actorId: $actorId\n      action: $action\n      actions: $actions\n      since: $since\n      until: $until\n      before: $before\n      limit: $limit\n    ) {\n      id\n      actorId\n      action\n      targetKind\n      targetId\n      before\n      after\n      createdAt\n    }\n  }\n": typeof types.AuditDocument,
    "\n  fragment AvatarFiles on CustomAvatar {\n    animated\n    animatedPreferred\n    staticUrl\n    animatedUrl\n    sizes {\n      size\n      staticUrl\n      animatedUrl\n    }\n  }\n": typeof types.AvatarFilesFragmentDoc,
    "\n  fragment AvatarPictureFields on AvatarPicture {\n    id\n    state\n    error\n    animated\n    width\n    height\n    createdAt\n    files {\n      ...AvatarFiles\n    }\n  }\n": typeof types.AvatarPictureFieldsFragmentDoc,
    "\n  fragment MyAvatarsFields on MyAvatars {\n    subscribed\n    currentId\n    animated\n    fallbackPlatform\n    fallbackAvatar\n    blocked {\n      until\n    }\n    limits {\n      maxBytes\n      maxSide\n      maxFrames\n      maxDurationMs\n      history\n      uploadsPerHour\n    }\n    pictures {\n      ...AvatarPictureFields\n    }\n  }\n": typeof types.MyAvatarsFieldsFragmentDoc,
    "\n  query MyAvatars {\n    myAvatars {\n      ...MyAvatarsFields\n    }\n  }\n": typeof types.MyAvatarsDocument,
    "\n  mutation SetAvatar($id: String) {\n    setAvatar(id: $id) {\n      ...MyAvatarsFields\n    }\n  }\n": typeof types.SetAvatarDocument,
    "\n  mutation SetAvatarAnimated($animated: Boolean!) {\n    setAvatarAnimated(animated: $animated) {\n      ...MyAvatarsFields\n    }\n  }\n": typeof types.SetAvatarAnimatedDocument,
    "\n  mutation DeleteAvatar($id: String!) {\n    deleteAvatar(id: $id) {\n      ...MyAvatarsFields\n    }\n  }\n": typeof types.DeleteAvatarDocument,
    "\n  fragment AdminAvatarFields on AdminAvatar {\n    shown\n    pictures\n    current {\n      ...AvatarPictureFields\n    }\n    restriction {\n      id\n      until\n      reason\n      createdAt\n      createdBy {\n        id\n        displayName\n      }\n    }\n  }\n": typeof types.AdminAvatarFieldsFragmentDoc,
    "\n  query AccountAvatar($accountId: String!) {\n    accountAvatar(accountId: $accountId) {\n      ...AdminAvatarFields\n    }\n  }\n": typeof types.AccountAvatarDocument,
    "\n  mutation RemoveAccountAvatar($accountId: String!, $reason: String!) {\n    removeAccountAvatar(accountId: $accountId, reason: $reason)\n  }\n": typeof types.RemoveAccountAvatarDocument,
    "\n  mutation RestrictAvatarUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {\n    restrictAvatarUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {\n      ...AdminAvatarFields\n    }\n  }\n": typeof types.RestrictAvatarUploadsDocument,
    "\n  mutation LiftAvatarRestriction($accountId: String!) {\n    liftAvatarRestriction(accountId: $accountId) {\n      ...AdminAvatarFields\n    }\n  }\n": typeof types.LiftAvatarRestrictionDocument,
    "\n  query BlockedPictures {\n    blockedPictures {\n      total\n      items {\n        sha256\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n": typeof types.BlockedPicturesDocument,
    "\n  mutation LiftPictureBlock($sha256: String!) {\n    liftPictureBlock(sha256: $sha256)\n  }\n": typeof types.LiftPictureBlockDocument,
    "\n  fragment BugReportFields on BugReport {\n    id\n    summary\n    details\n    page\n    client\n    status\n    priority\n    reporter {\n      id\n      displayName\n      avatar\n    }\n    assignee {\n      id\n      displayName\n      avatar\n    }\n    createdAt\n    updatedAt\n    doneAt\n  }\n": typeof types.BugReportFieldsFragmentDoc,
    "\n  mutation ReportBug($input: BugReportInput!) {\n    reportBug(input: $input) {\n      id\n    }\n  }\n": typeof types.ReportBugDocument,
    "\n  query BugReports($page: Int!, $perPage: Int!, $filter: BugReportFilter) {\n    bugReports(page: $page, perPage: $perPage, filter: $filter) {\n      total\n      page\n      perPage\n      items {\n        ...BugReportFields\n      }\n    }\n  }\n": typeof types.BugReportsDocument,
    "\n  query BugReport($id: String!) {\n    bugReport(id: $id) {\n      ...BugReportFields\n    }\n  }\n": typeof types.BugReportDocument,
    "\n  query BugReportCounts {\n    bugReportCounts {\n      open\n      inProgress\n      done\n      closed\n      mine\n    }\n  }\n": typeof types.BugReportCountsDocument,
    "\n  query BugAssignees {\n    bugAssignees {\n      id\n      displayName\n      avatar\n    }\n  }\n": typeof types.BugAssigneesDocument,
    "\n  mutation UpdateBugReport($id: String!, $input: BugReportUpdate!) {\n    updateBugReport(id: $id, input: $input) {\n      ...BugReportFields\n    }\n  }\n": typeof types.UpdateBugReportDocument,
    "\n  fragment CampaignFields on Campaign {\n    id\n    name\n    title\n    body\n    trigger\n    reward\n    trialDays\n    autoRenew\n    repeat\n    enabled\n    startsAt\n    endsAt\n    note\n    active\n    triggered\n    started\n    claimed\n    createdAt\n    updatedAt\n  }\n": typeof types.CampaignFieldsFragmentDoc,
    "\n  query Campaigns {\n    campaigns {\n      ...CampaignFields\n    }\n  }\n": typeof types.CampaignsDocument,
    "\n  mutation CreateCampaign($input: CampaignInput!) {\n    createCampaign(input: $input) {\n      ...CampaignFields\n    }\n  }\n": typeof types.CreateCampaignDocument,
    "\n  mutation UpdateCampaign($id: String!, $input: CampaignInput!) {\n    updateCampaign(id: $id, input: $input) {\n      ...CampaignFields\n    }\n  }\n": typeof types.UpdateCampaignDocument,
    "\n  mutation DeleteCampaign($id: String!) {\n    deleteCampaign(id: $id)\n  }\n": typeof types.DeleteCampaignDocument,
    "\n  fragment CampaignOfferFields on CampaignOffer {\n    campaignId\n    title\n    body\n    trigger\n    reward\n    trialDays\n    autoRenew\n    endsAt\n    state\n    dismissed\n    reason\n    claimedAt\n    trialStartsAt\n    moves\n    firstPaymentAt\n  }\n": typeof types.CampaignOfferFieldsFragmentDoc,
    "\n  query MyCampaignOffers {\n    myCampaignOffers {\n      ...CampaignOfferFields\n    }\n  }\n": typeof types.MyCampaignOffersDocument,
    "\n  mutation ClaimCampaignOffer($campaignId: String!) {\n    claimCampaignOffer(campaignId: $campaignId) {\n      offer {\n        ...CampaignOfferFields\n      }\n      checkout {\n        transactionId\n        checkoutUrl\n        provider\n      }\n    }\n  }\n": typeof types.ClaimCampaignOfferDocument,
    "\n  mutation DismissCampaignOffer($campaignId: String!) {\n    dismissCampaignOffer(campaignId: $campaignId)\n  }\n": typeof types.DismissCampaignOfferDocument,
    "\n  fragment CampaignRuleFields on CampaignRule {\n    id\n    name\n    event\n    enabled\n    oncePerAccount\n    startsAt\n    endsAt\n    givesCampaignId\n    givesTrigger\n    json\n    fired\n    lastFiredAt\n    createdAt\n    updatedAt\n  }\n": typeof types.CampaignRuleFieldsFragmentDoc,
    "\n  query CampaignRules {\n    campaignRules {\n      ...CampaignRuleFields\n    }\n  }\n": typeof types.CampaignRulesDocument,
    "\n  query CampaignRuleCatalog {\n    campaignRuleCatalog {\n      version\n      events {\n        name\n        description\n        template\n        fields {\n          name\n          kind\n          description\n          ops\n          values\n        }\n      }\n    }\n  }\n": typeof types.CampaignRuleCatalogDocument,
    "\n  query ValidateCampaignRule($json: String!) {\n    validateCampaignRule(json: $json) {\n      ok\n      problems {\n        path\n        message\n      }\n      json\n      notes\n    }\n  }\n": typeof types.ValidateCampaignRuleDocument,
    "\n  mutation ImportCampaignRule($json: String!) {\n    importCampaignRule(json: $json) {\n      ...CampaignRuleFields\n    }\n  }\n": typeof types.ImportCampaignRuleDocument,
    "\n  mutation SetCampaignRuleEnabled($id: String!, $enabled: Boolean!) {\n    setCampaignRuleEnabled(id: $id, enabled: $enabled) {\n      ...CampaignRuleFields\n    }\n  }\n": typeof types.SetCampaignRuleEnabledDocument,
    "\n  mutation DeleteCampaignRule($id: String!) {\n    deleteCampaignRule(id: $id)\n  }\n": typeof types.DeleteCampaignRuleDocument,
    "\n  query Channel($platform: Platform!, $login: String!) {\n    channelByLogin(platform: $platform, login: $login) {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.ChannelDocument,
    "\n  query ChannelActivatableSets($platform: Platform!, $id: String!) {\n    channelActivatableSets(platform: $platform, id: $id) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      sets {\n        id\n        name\n        visibility\n        capacity\n        slotsUsed\n      }\n    }\n  }\n": typeof types.ChannelActivatableSetsDocument,
    "\n  fragment CosmeticImageFields on CosmeticImage {\n    id\n    kind\n    host\n    animated\n    ready\n    width\n    height\n    files {\n      name\n      width\n      height\n      isStatic\n    }\n  }\n": typeof types.CosmeticImageFieldsFragmentDoc,
    "\n  fragment BadgeFields on Badge {\n    id\n    name\n    tooltip\n    requiresSubscription\n    createdAt\n    image {\n      ...CosmeticImageFields\n    }\n  }\n": typeof types.BadgeFieldsFragmentDoc,
    "\n  fragment PaintFields on Paint {\n    id\n    name\n    kind\n    requiresSubscription\n    createdAt\n    angle\n    repeat\n    shape\n    color\n    stops {\n      at\n      color\n    }\n    shadows {\n      x\n      y\n      radius\n      color\n    }\n    image {\n      ...CosmeticImageFields\n    }\n  }\n": typeof types.PaintFieldsFragmentDoc,
    "\n  query Cosmetics {\n    cosmetics {\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      fonts {\n        id\n        name\n        url\n      }\n    }\n  }\n": typeof types.CosmeticsDocument,
    "\n  query UserCosmetics($platform: Platform!, $userIds: [String!]!) {\n    userCosmetics(platform: $platform, userIds: $userIds) {\n      platformUserId\n      badgeId\n      paintId\n      fontId\n    }\n  }\n": typeof types.UserCosmeticsDocument,
    "\n  query AccountCosmetics($accountIds: [String!]!) {\n    accountCosmetics(accountIds: $accountIds, withNameColor: true) {\n      accountId\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n      fontId\n      nameColor\n    }\n  }\n": typeof types.AccountCosmeticsDocument,
    "\n  query AccountProfile($accountId: String!) {\n    accountProfile(accountId: $accountId) {\n      account {\n        id\n        displayName\n        avatar\n        avatarCustom {\n          animated\n        }\n      }\n      identities {\n        platform\n        login\n        displayName\n        platformUserId\n      }\n      roles {\n        id\n        name\n        color\n      }\n      roleColor\n      activeSets {\n        platform\n        login\n        setId\n        setName\n      }\n      editors {\n        id\n        displayName\n        avatar\n      }\n      createdAt\n    }\n  }\n": typeof types.AccountProfileDocument,
    "\n  query CosmeticCollection($accountId: String!) {\n    cosmeticCollection(accountId: $accountId) {\n      accountId\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n    }\n  }\n": typeof types.CosmeticCollectionDocument,
    "\n  query MyCosmetics($accountId: String) {\n    myCosmetics(accountId: $accountId) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      badgeId\n      paintId\n      fontId\n      canUseFonts\n      subscribed\n      subscriptionEndsAt\n      lockedBadgeIds\n      lockedPaintIds\n      rewardBadgeIds\n      rewardPaintIds\n    }\n  }\n": typeof types.MyCosmeticsDocument,
    "\n  mutation SelectBadge($badgeId: String, $ownerId: String) {\n    selectCosmetics(badgeId: $badgeId, ownerId: $ownerId) {\n      badgeId\n      paintId\n    }\n  }\n": typeof types.SelectBadgeDocument,
    "\n  mutation SelectPaint($paintId: String, $ownerId: String) {\n    selectCosmetics(paintId: $paintId, ownerId: $ownerId) {\n      badgeId\n      paintId\n    }\n  }\n": typeof types.SelectPaintDocument,
    "\n  mutation SelectFont($fontId: String, $ownerId: String) {\n    selectCosmetics(fontId: $fontId, ownerId: $ownerId) {\n      fontId\n    }\n  }\n": typeof types.SelectFontDocument,
    "\n  query CosmeticImage($id: String!) {\n    cosmeticImage(id: $id) {\n      ...CosmeticImageFields\n    }\n  }\n": typeof types.CosmeticImageDocument,
    "\n  query CosmeticCounts {\n    cosmeticCounts {\n      badges {\n        id\n        owners\n      }\n      paints {\n        id\n        owners\n      }\n    }\n  }\n": typeof types.CosmeticCountsDocument,
    "\n  query Entitlements($kind: CosmeticKind!, $accountId: String, $cosmeticId: String, $page: Int, $perPage: Int) {\n    cosmeticEntitlements(kind: $kind, accountId: $accountId, cosmeticId: $cosmeticId, page: $page, perPage: $perPage) {\n      total\n      items {\n        account {\n          id\n          displayName\n          avatar\n        }\n        kind\n        cosmeticId\n        source\n        reason\n        grantedBy {\n          id\n          displayName\n        }\n        grantedAt\n      }\n    }\n  }\n": typeof types.EntitlementsDocument,
    "\n  mutation CreateBadge($input: CreateBadgeInput!) {\n    createBadge(input: $input) {\n      ...BadgeFields\n    }\n  }\n": typeof types.CreateBadgeDocument,
    "\n  mutation UpdateBadge($id: String!, $input: UpdateBadgeInput!) {\n    updateBadge(id: $id, input: $input) {\n      ...BadgeFields\n    }\n  }\n": typeof types.UpdateBadgeDocument,
    "\n  query BadgeSiteNames {\n    badgeSiteNames {\n      badgeId\n      siteName\n    }\n  }\n": typeof types.BadgeSiteNamesDocument,
    "\n  mutation SetBadgeSiteName($badgeId: String!, $siteName: String) {\n    setBadgeSiteName(badgeId: $badgeId, siteName: $siteName) {\n      badgeId\n      siteName\n    }\n  }\n": typeof types.SetBadgeSiteNameDocument,
    "\n  mutation RemakeCosmeticImage($id: String!) {\n    remakeCosmeticImage(id: $id) {\n      ...CosmeticImageFields\n    }\n  }\n": typeof types.RemakeCosmeticImageDocument,
    "\n  mutation DeleteBadge($id: String!) {\n    deleteBadge(id: $id)\n  }\n": typeof types.DeleteBadgeDocument,
    "\n  mutation SetCosmeticRequiresSubscription($kind: CosmeticKind!, $id: String!, $required: Boolean!) {\n    setCosmeticRequiresSubscription(kind: $kind, id: $id, required: $required)\n  }\n": typeof types.SetCosmeticRequiresSubscriptionDocument,
    "\n  mutation DeletePaint($id: String!) {\n    deletePaint(id: $id)\n  }\n": typeof types.DeletePaintDocument,
    "\n  mutation GrantCosmetic($input: GrantCosmeticInput!) {\n    grantCosmetic(input: $input) {\n      cosmeticId\n    }\n  }\n": typeof types.GrantCosmeticDocument,
    "\n  mutation RevokeCosmetic($accountId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $reason: String) {\n    revokeCosmetic(accountId: $accountId, kind: $kind, cosmeticId: $cosmeticId, reason: $reason)\n  }\n": typeof types.RevokeCosmeticDocument,
    "\n  query AccountAllCosmetics($accountId: String!) {\n    accountAllCosmetics(accountId: $accountId) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": typeof types.AccountAllCosmeticsDocument,
    "\n  mutation SetAllCosmetics($accountId: String!, $enabled: Boolean!) {\n    setAllCosmetics(accountId: $accountId, enabled: $enabled) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": typeof types.SetAllCosmeticsDocument,
    "\n  fragment DeckCosmeticsFields on DeckCosmetics {\n    available\n    twitchId\n    picked\n    shown\n    badges {\n      id\n      title\n      number\n      animated\n      images {\n        size\n        url\n      }\n      animatedImages {\n        size\n        url\n      }\n    }\n    plus {\n      active\n      status\n      shown\n      live {\n        size\n        url\n      }\n    }\n  }\n": typeof types.DeckCosmeticsFieldsFragmentDoc,
    "\n  query MyDeckCosmetics($twitchId: String) {\n    myDeckCosmetics(twitchId: $twitchId) {\n      ...DeckCosmeticsFields\n    }\n  }\n": typeof types.MyDeckCosmeticsDocument,
    "\n  mutation PickDeckBadge($twitchId: String!, $badge: String) {\n    pickDeckBadge(twitchId: $twitchId, badge: $badge) {\n      ...DeckCosmeticsFields\n    }\n  }\n": typeof types.PickDeckBadgeDocument,
    "\n  fragment StaffDeveloperAppFields on StaffDeveloperApp {\n    id\n    clientId\n    name\n    description\n    homepage\n    owner {\n      id\n      displayName\n      avatar\n    }\n    status\n    scopes\n    blockedScopes\n    deviceSignIn\n    redirectPath\n    redirectUris\n    createdAt\n    updatedAt\n    lastUsedAt\n    users\n    revokedAt\n    revokedReason\n    revokedBy {\n      id\n      displayName\n    }\n  }\n": typeof types.StaffDeveloperAppFieldsFragmentDoc,
    "\n  query DeveloperApps($page: Int!, $perPage: Int!, $filter: DeveloperAppFilter, $sort: DeveloperAppSort!) {\n    developerApps(page: $page, perPage: $perPage, filter: $filter, sort: $sort) {\n      items {\n        ...StaffDeveloperAppFields\n      }\n      total\n      page\n      perPage\n    }\n  }\n": typeof types.DeveloperAppsDocument,
    "\n  query DeveloperApp($id: String!) {\n    developerApp(id: $id) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": typeof types.DeveloperAppDocument,
    "\n  query DeveloperAppStats($id: String!, $days: Int!) {\n    developerAppStats(id: $id, days: $days) {\n      users\n      sessions\n      activeWeek\n      activeMonth\n      countedFrom\n      days {\n        day\n        requests\n        signIns\n        refused\n      }\n      scopes {\n        scope\n        users\n        uses\n      }\n    }\n  }\n": typeof types.DeveloperAppStatsDocument,
    "\n  mutation RevokeDeveloperApp($id: String!, $reason: String) {\n    revokeDeveloperApp(id: $id, reason: $reason) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": typeof types.RevokeDeveloperAppDocument,
    "\n  mutation RestoreDeveloperApp($id: String!) {\n    restoreDeveloperApp(id: $id) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": typeof types.RestoreDeveloperAppDocument,
    "\n  mutation SetDeveloperAppScopes($id: String!, $scopes: [String!]!) {\n    setDeveloperAppScopes(id: $id, scopes: $scopes) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": typeof types.SetDeveloperAppScopesDocument,
    "\n  query MyApiKeys {\n    myApiKeys {\n      id\n      name\n      prefix\n      createdAt\n      lastUsedAt\n      usage {\n        day\n        requests\n      }\n    }\n  }\n": typeof types.MyApiKeysDocument,
    "\n  mutation CreateApiKey($name: String!) {\n    createApiKey(name: $name) {\n      key\n      apiKey {\n        id\n        name\n        prefix\n        createdAt\n        lastUsedAt\n        usage {\n          day\n          requests\n        }\n      }\n    }\n  }\n": typeof types.CreateApiKeyDocument,
    "\n  mutation RevokeApiKey($id: String!) {\n    revokeApiKey(id: $id)\n  }\n": typeof types.RevokeApiKeyDocument,
    "\n  fragment DeveloperAppFields on DeveloperApp {\n    id\n    clientId\n    name\n    description\n    homepage\n    scopes\n    deviceSignIn\n    redirectPath\n    redirectUris\n    createdAt\n    updatedAt\n    revokedAt\n    revokedReason\n    blockedScopes\n  }\n": typeof types.DeveloperAppFieldsFragmentDoc,
    "\n  query MyApps {\n    myApps {\n      ...DeveloperAppFields\n    }\n  }\n": typeof types.MyAppsDocument,
    "\n  mutation CreateApp($input: DeveloperAppInput!) {\n    createApp(input: $input) {\n      ...DeveloperAppFields\n    }\n  }\n": typeof types.CreateAppDocument,
    "\n  mutation UpdateApp($id: String!, $input: DeveloperAppInput!) {\n    updateApp(id: $id, input: $input) {\n      ...DeveloperAppFields\n    }\n  }\n": typeof types.UpdateAppDocument,
    "\n  mutation DeleteApp($id: String!) {\n    deleteApp(id: $id)\n  }\n": typeof types.DeleteAppDocument,
    "\n  fragment WebhookFields on Webhook {\n    id\n    url\n    events\n    enabled\n    disabledReason\n    failedDeliveries\n    createdAt\n  }\n": typeof types.WebhookFieldsFragmentDoc,
    "\n  query ChannelWebhooks($platform: Platform!, $id: String!) {\n    channelWebhooks(platform: $platform, id: $id) {\n      ...WebhookFields\n    }\n  }\n": typeof types.ChannelWebhooksDocument,
    "\n  mutation CreateWebhook($platform: Platform!, $id: String!, $input: CreateWebhookInput!) {\n    createWebhook(platform: $platform, id: $id, input: $input) {\n      secret\n      webhook {\n        ...WebhookFields\n      }\n    }\n  }\n": typeof types.CreateWebhookDocument,
    "\n  mutation UpdateWebhook($id: String!, $input: UpdateWebhookInput!) {\n    updateWebhook(id: $id, input: $input) {\n      ...WebhookFields\n    }\n  }\n": typeof types.UpdateWebhookDocument,
    "\n  mutation DeleteWebhook($id: String!) {\n    deleteWebhook(id: $id)\n  }\n": typeof types.DeleteWebhookDocument,
    "\n  mutation RotateWebhookSecret($id: String!) {\n    rotateWebhookSecret(id: $id) {\n      secret\n      webhook {\n        ...WebhookFields\n      }\n    }\n  }\n": typeof types.RotateWebhookSecretDocument,
    "\n  mutation TestWebhook($id: String!) {\n    testWebhook(id: $id) {\n      id\n      state\n    }\n  }\n": typeof types.TestWebhookDocument,
    "\n  query WebhookDeliveries($id: String!) {\n    webhookDeliveries(id: $id) {\n      id\n      eventType\n      eventId\n      state\n      attempts\n      responseStatus\n      error\n      durationMs\n      createdAt\n      finishedAt\n    }\n  }\n": typeof types.WebhookDeliveriesDocument,
    "\n  fragment AccountEditorFields on AccountEditor {\n    account {\n      id\n      displayName\n      avatar\n    }\n    permissions\n    allSets\n    setIds\n    grantedBy {\n      id\n      displayName\n    }\n    grantedAt\n  }\n": typeof types.AccountEditorFieldsFragmentDoc,
    "\n  query Editors {\n    accountEditors {\n      ...AccountEditorFields\n    }\n    editorOf {\n      account {\n        id\n        displayName\n        avatar\n      }\n      permissions\n      allSets\n      setIds\n      grantedAt\n    }\n    mySets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n  }\n": typeof types.EditorsDocument,
    "\n  mutation AddAccountEditor($input: AddAccountEditorInput!) {\n    addAccountEditor(input: $input) {\n      ...AccountEditorFields\n    }\n  }\n": typeof types.AddAccountEditorDocument,
    "\n  mutation UpdateAccountEditor($ownerId: String, $accountId: String!, $permissions: [EditorPermission!]!, $setIds: [String!]) {\n    updateAccountEditor(ownerId: $ownerId, accountId: $accountId, permissions: $permissions, setIds: $setIds) {\n      ...AccountEditorFields\n    }\n  }\n": typeof types.UpdateAccountEditorDocument,
    "\n  mutation RemoveAccountEditor($ownerId: String, $accountId: String!) {\n    removeAccountEditor(ownerId: $ownerId, accountId: $accountId)\n  }\n": typeof types.RemoveAccountEditorDocument,
    "\n  mutation ReportEmote($id: String!, $reason: String!) {\n    reportEmote(id: $id, reason: $reason) {\n      id\n    }\n  }\n": typeof types.ReportEmoteDocument,
    "\n  query MySetNames {\n    mySets {\n      id\n      name\n      kind\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n": typeof types.MySetNamesDocument,
    "\n  query SearchByOwner($owner: String!, $page: Int, $perPage: Int, $sort: EmoteSort, $after: String) {\n    searchEmotes(query: \"\", owner: $owner, page: $page, perPage: $perPage, sort: $sort, after: $after) {\n      total\n      page\n      perPage\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": typeof types.SearchByOwnerDocument,
    "\n  query AdminAccount($accountId: String!) {\n    adminAccount(accountId: $accountId) {\n      id\n      displayName\n      avatar\n      createdAt\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n      identities {\n        platform\n        platformUserId\n        login\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.AdminAccountDocument,
    "\n  mutation TransferEmote($id: String!, $toAccountId: String!) {\n    transferEmote(id: $id, toAccountId: $toAccountId) {\n      ...EmoteFields\n    }\n  }\n": typeof types.TransferEmoteDocument,
    "\n  query AccountEmotes($accountId: String!, $page: Int, $perPage: Int, $after: String) {\n    accountEmotes(accountId: $accountId, page: $page, perPage: $perPage, after: $after) {\n      total\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": typeof types.AccountEmotesDocument,
    "\n  query AccountReports($accountId: String!) {\n    accountReports(accountId: $accountId) {\n      about {\n        ...ReportFields\n      }\n      by {\n        ...ReportFields\n      }\n    }\n  }\n": typeof types.AccountReportsDocument,
    "\n  query PublicAccount($id: String!) {\n    account(id: $id) {\n      id\n      displayName\n      avatar\n    }\n  }\n": typeof types.PublicAccountDocument,
    "\n  query EmoteChannels($id: String!, $limit: Int, $offset: Int) {\n    emoteChannels(id: $id, limit: $limit, offset: $offset) {\n      platform\n      login\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.EmoteChannelsDocument,
    "\n  mutation RestoreEmote($id: String!) {\n    restoreEmote(id: $id) {\n      id\n      name\n    }\n  }\n": typeof types.RestoreEmoteDocument,
    "\n  query EmoteChannelUses($id: String!, $limit: Int, $offset: Int) {\n    emoteChannelUses(id: $id, limit: $limit, offset: $offset, perAccount: true) {\n      setId\n      setName\n      alias\n      aliases\n      addedAt\n      channel {\n        platform\n        login\n        account {\n          id\n          displayName\n          avatar\n        }\n      }\n      others {\n        setId\n        setName\n        alias\n        aliases\n        channel {\n          platform\n          login\n        }\n      }\n    }\n  }\n": typeof types.EmoteChannelUsesDocument,
    "\n  query EmoteLifecycle($emoteId: String!, $before: String, $limit: Int) {\n    emoteLifecycle(emoteId: $emoteId, before: $before, limit: $limit) {\n      next\n      entries {\n        id\n        kind\n        at\n        detail\n        previous\n        actor {\n          id\n          displayName\n          avatar\n        }\n      }\n    }\n  }\n": typeof types.EmoteLifecycleDocument,
    "\n  mutation EmoteReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {\n    reviewApprovals(ids: $ids, input: $input, seen: $seen, idempotencyKey: $idempotencyKey) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": typeof types.EmoteReviewApprovalsDocument,
    "\n  mutation RequestEmoteListing($id: String!) {\n    requestEmoteListing(id: $id) {\n      ...EmoteFields\n    }\n  }\n": typeof types.RequestEmoteListingDocument,
    "\n  query EmoteMergePreview($id: String!, $intoId: String!) {\n    emoteMergePreview(id: $id, intoId: $intoId) {\n      source {\n        ...EmoteFields\n      }\n      target {\n        ...EmoteFields\n      }\n      followed\n      moves\n      collapses {\n        setId\n        setName\n        keptName\n        droppedName\n      }\n      dropped\n    }\n  }\n": typeof types.EmoteMergePreviewDocument,
    "\n  mutation MergeEmote($id: String!, $intoId: String!) {\n    mergeEmote(id: $id, intoId: $intoId) {\n      sourceId\n      target {\n        ...EmoteFields\n      }\n      moved\n      collapsed {\n        setId\n        setName\n        keptName\n        droppedName\n      }\n      dropped\n    }\n  }\n": typeof types.MergeEmoteDocument,
    "\n  query EmoteSlotRules {\n    emoteSlotSettings {\n      base\n      step\n      max\n    }\n  }\n": typeof types.EmoteSlotRulesDocument,
    "\n  query EmoteSlotSettings {\n    emoteSlotSettings {\n      base\n      step\n      max\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n  }\n": typeof types.EmoteSlotSettingsDocument,
    "\n  query EmoteSlotPreview($input: EmoteSlotSettingsInput!) {\n    emoteSlotPreview(input: $input) {\n      accounts\n      sets\n      kept\n    }\n  }\n": typeof types.EmoteSlotPreviewDocument,
    "\n  mutation SetEmoteSlotSettings($input: EmoteSlotSettingsInput!) {\n    setEmoteSlotSettings(input: $input) {\n      settings {\n        base\n        step\n        max\n        updatedAt\n        updatedBy {\n          id\n          displayName\n        }\n      }\n      accounts\n      sets\n    }\n  }\n": typeof types.SetEmoteSlotSettingsDocument,
    "\n  fragment EmoteFields on Emote {\n    id\n    name\n    state\n    processing\n    animated\n    tags\n    host\n    createdAt\n    channelCount\n    visibility\n    approvals {\n      publicListing\n      personalUse\n      listingRequested\n    }\n    flags {\n      zeroWidth\n      private\n      wide\n    }\n    owner {\n      id\n      displayName\n      avatar\n    }\n    deleted {\n      at\n    }\n    files {\n      name\n      format\n      scale\n      width\n      height\n      size\n      isStatic\n    }\n  }\n": typeof types.EmoteFieldsFragmentDoc,
    "\n  query Search(\n    $query: String!\n    $animated: Boolean\n    $page: Int\n    $perPage: Int\n    $sort: EmoteSort\n    $flags: [EmoteFlag!]\n    $tags: [String!]\n    $exact: Boolean\n    $window: TrendingWindow\n    $after: String\n    $includeDeleted: Boolean\n  ) {\n    searchEmotes(\n      query: $query\n      animated: $animated\n      page: $page\n      perPage: $perPage\n      sort: $sort\n      flags: $flags\n      tags: $tags\n      exact: $exact\n      window: $window\n      after: $after\n      includeDeleted: $includeDeleted\n    ) {\n      total\n      page\n      perPage\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": typeof types.SearchDocument,
    "\n  query FindPeople($query: String!, $page: Int, $perPage: Int, $after: String) {\n    searchAccounts(query: $query, page: $page, perPage: $perPage, after: $after) {\n      total\n      page\n      perPage\n      next\n      items {\n        account {\n          id\n          displayName\n          avatar\n        }\n        identities {\n          platform\n          login\n          displayName\n        }\n      }\n    }\n  }\n": typeof types.FindPeopleDocument,
    "\n  query Emote($id: String!) {\n    emote(id: $id) {\n      ...EmoteFields\n      mergedInto\n      deleted {\n        at\n        restorableUntil\n        by {\n          id\n          displayName\n          avatar\n        }\n      }\n    }\n  }\n": typeof types.EmoteDocument,
    "\n  query EmoteTrending($id: String!, $window: TrendingWindow) {\n    emoteTrending(id: $id, window: $window) {\n      rank\n      channels\n      window\n    }\n  }\n": typeof types.EmoteTrendingDocument,
    "\n  query EventPage($slug: String!) {\n    event(slug: $slug) {\n      id\n      slug\n      title\n      description\n      banner {\n        ...CosmeticImageFields\n      }\n      state\n      claimFrom\n      claimUntil\n      claimRoleName\n      claimOpen\n      holderCount\n      held\n      set {\n        id\n        name\n        capacity\n        emotes {\n          name\n          zeroWidth\n          addedAt\n          emote {\n            ...EmoteFields\n          }\n        }\n      }\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      giftGoals {\n        giftsNeeded\n        countsFrom\n        countsUntil\n        cosmetics {\n          kind\n          id\n          name\n          badge {\n            ...BadgeFields\n          }\n          paint {\n            ...PaintFields\n          }\n        }\n      }\n    }\n  }\n": typeof types.EventPageDocument,
    "\n  query MyEventGiftProgress($eventId: String!) {\n    myEventGiftProgress(eventId: $eventId) {\n      gifts\n      goals {\n        goalId\n        giftsNeeded\n        gifts\n        reached\n      }\n    }\n  }\n": typeof types.MyEventGiftProgressDocument,
    "\n  query AccountEventSets($accountId: String!) {\n    accountEventSets(accountId: $accountId) {\n      event {\n        id\n        slug\n        title\n        state\n      }\n      set {\n        id\n        name\n        kind\n        capacity\n        slotsUsed\n        emotes {\n          name\n          emote {\n            ...EmoteFields\n          }\n        }\n      }\n      source\n      earnedAt\n    }\n  }\n": typeof types.AccountEventSetsDocument,
    "\n  mutation ClaimEvent($eventId: String!) {\n    claimEvent(eventId: $eventId) {\n      id\n      held\n      holderCount\n      claimOpen\n    }\n  }\n": typeof types.ClaimEventDocument,
    "\n  fragment GlobalSetsFields on GlobalSets {\n    activeId\n    returnSetId\n    returnAt\n    sets {\n      id\n      name\n      emoteCount\n      capacity\n      active\n      createdAt\n    }\n    schedule {\n      setId\n      startsAt\n      endsAt\n      revertSetId\n    }\n  }\n": typeof types.GlobalSetsFieldsFragmentDoc,
    "\n  query GlobalSets {\n    globalSets {\n      ...GlobalSetsFields\n    }\n  }\n": typeof types.GlobalSetsDocument,
    "\n  mutation CreateGlobalSet($name: String!, $copyFrom: String) {\n    createGlobalSet(name: $name, copyFrom: $copyFrom) {\n      id\n      name\n    }\n  }\n": typeof types.CreateGlobalSetDocument,
    "\n  mutation SetActiveGlobalSet($id: String!) {\n    setActiveGlobalSet(id: $id, keepSchedule: true) {\n      ...GlobalSetsFields\n    }\n  }\n": typeof types.SetActiveGlobalSetDocument,
    "\n  mutation ScheduleGlobalSet($id: String!, $startsAt: String!, $endsAt: String) {\n    scheduleGlobalSet(id: $id, startsAt: $startsAt, endsAt: $endsAt) {\n      ...GlobalSetsFields\n    }\n  }\n": typeof types.ScheduleGlobalSetDocument,
    "\n  mutation CancelGlobalSetSchedule {\n    cancelGlobalSetSchedule {\n      ...GlobalSetsFields\n    }\n  }\n": typeof types.CancelGlobalSetScheduleDocument,
    "\n  fragment ImportJobFields on ImportJob {\n    id\n    provider\n    state\n    total\n    done\n    imported\n    skipped\n    failed\n    error\n    createdAt\n    finishedAt\n    items {\n      externalId\n      name\n      outcome\n      reason\n      emoteId\n    }\n  }\n": typeof types.ImportJobFieldsFragmentDoc,
    "\n  query ImportSources {\n    importSources {\n      provider\n      name\n      available\n      reason\n      message\n      importable\n      alreadyImported\n      note\n      runningJobId\n    }\n  }\n": typeof types.ImportSourcesDocument,
    "\n  query ImportPreview($provider: ImportProvider!) {\n    importPreview(provider: $provider) {\n      provider\n      note\n      maxPerImport\n      emotes {\n        externalId\n        name\n        tags\n        animated\n        width\n        height\n        originListing\n        originPersonal\n        publicListing\n        personalUse\n        personalReason\n        private\n        zeroWidth\n        notes\n        previewUrl\n        alreadyImported\n        emoteId\n        checked\n      }\n    }\n  }\n": typeof types.ImportPreviewDocument,
    "\n  mutation StartImport($input: StartImportInput!) {\n    startImport(input: $input) {\n      ...ImportJobFields\n    }\n  }\n": typeof types.StartImportDocument,
    "\n  query ImportJob($id: String!) {\n    importJob(id: $id) {\n      ...ImportJobFields\n    }\n  }\n": typeof types.ImportJobDocument,
    "\n  mutation DismissImportPrompt {\n    dismissImportPrompt\n  }\n": typeof types.DismissImportPromptDocument,
    "\n  fragment IssuedTokenFields on IssuedToken {\n    id\n    name\n    createdAt\n    expiresAt\n    expired\n    revealedAt\n    lastUsedAt\n  }\n": typeof types.IssuedTokenFieldsFragmentDoc,
    "\n  query MyIssuedTokens {\n    myIssuedTokens {\n      ...IssuedTokenFields\n    }\n  }\n": typeof types.MyIssuedTokensDocument,
    "\n  mutation RevealIssuedToken($id: String!) {\n    revealIssuedToken(id: $id) {\n      token\n      issuedToken {\n        ...IssuedTokenFields\n      }\n    }\n  }\n": typeof types.RevealIssuedTokenDocument,
    "\n  mutation RevokeIssuedToken($id: String!) {\n    revokeIssuedToken(id: $id)\n  }\n": typeof types.RevokeIssuedTokenDocument,
    "\n  query AccountIssuedTokens($accountId: String!) {\n    accountIssuedTokens(accountId: $accountId) {\n      ...IssuedTokenFields\n      createdById\n    }\n  }\n": typeof types.AccountIssuedTokensDocument,
    "\n  mutation CreateIssuedToken($accountId: String!, $input: IssuedTokenInput!) {\n    createIssuedToken(accountId: $accountId, input: $input) {\n      ...IssuedTokenFields\n      createdById\n    }\n  }\n": typeof types.CreateIssuedTokenDocument,
    "\n  mutation DeleteIssuedToken($id: String!) {\n    deleteIssuedToken(id: $id)\n  }\n": typeof types.DeleteIssuedTokenDocument,
    "\n  fragment IpRestrictionFields on IpRestriction {\n    id\n    address\n    kind\n    reason\n    endsAt\n    createdAt\n    createdBy\n  }\n": typeof types.IpRestrictionFieldsFragmentDoc,
    "\n  query LinkedAccounts($accountId: String!) {\n    linkedAccounts(accountId: $accountId) {\n      account {\n        id\n        displayName\n      }\n      confidence\n      reasons {\n        kind\n        address\n        sameDevice\n        accounts\n        lastSeenAt\n      }\n      createdAt\n      blocked\n      uploadsBlocked\n      deleted\n    }\n  }\n": typeof types.LinkedAccountsDocument,
    "\n  query AccountAddresses($accountId: String!) {\n    accountAddresses(accountId: $accountId) {\n      address\n      firstSeenAt\n      lastSeenAt\n      accounts\n      restrictions {\n        ...IpRestrictionFields\n      }\n    }\n  }\n": typeof types.AccountAddressesDocument,
    "\n  query IpRestrictions {\n    ipRestrictions {\n      ...IpRestrictionFields\n    }\n  }\n": typeof types.IpRestrictionsDocument,
    "\n  mutation PlaceIpRestriction($input: IpRestrictionInput!) {\n    placeIpRestriction(input: $input) {\n      ...IpRestrictionFields\n    }\n  }\n": typeof types.PlaceIpRestrictionDocument,
    "\n  mutation LiftIpRestriction($id: String!) {\n    liftIpRestriction(id: $id)\n  }\n": typeof types.LiftIpRestrictionDocument,
    "\n  query EmoteModifiers($ids: [ID!]!, $perPage: Int) {\n    emoteModifiers {\n      code\n      name\n      moving\n    }\n    featured: emotes(ids: $ids) {\n      id\n      name\n      host\n      animated\n      processing\n      flags {\n        wide\n        zeroWidth\n      }\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n    searchEmotes(query: \"\", perPage: $perPage, animated: false) {\n      items {\n        id\n        name\n        host\n        animated\n        processing\n        flags {\n          wide\n          zeroWidth\n        }\n        files {\n          name\n          width\n          height\n          isStatic\n        }\n      }\n    }\n  }\n": typeof types.EmoteModifiersDocument,
    "\n  query MyChannels {\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      modifiers\n      account {\n        id\n        displayName\n      }\n    }\n    mySets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      modifiers\n      account {\n        id\n        displayName\n      }\n    }\n    editorSets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n    editorOf {\n      account {\n        id\n      }\n      permissions\n    }\n  }\n": typeof types.MyChannelsDocument,
    "\n  mutation UpdateChannel($platform: Platform!, $id: String!, $input: UpdateChannelSettingsInput!) {\n    updateChannelSettings(platform: $platform, id: $id, input: $input) {\n      activeSetId\n      allowPersonalEmotes\n      modifiers\n    }\n  }\n": typeof types.UpdateChannelDocument,
    "\n  query MyEmotes($page: Int, $perPage: Int) {\n    myEmotes(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": typeof types.MyEmotesDocument,
    "\n  mutation UpdateEmote($id: String!, $input: UpdateEmoteInput!) {\n    updateEmote(id: $id, input: $input) {\n      ...EmoteFields\n    }\n  }\n": typeof types.UpdateEmoteDocument,
    "\n  mutation DeleteEmote($id: String!) {\n    deleteEmote(id: $id)\n  }\n": typeof types.DeleteEmoteDocument,
    "\n  query NameRules {\n    nameRules {\n      scripts {\n        id\n        name\n        sample\n        enabled\n      }\n      symbols\n      updatedAt\n      updatedBy {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.NameRulesDocument,
    "\n  mutation SetNameScripts($blocked: [String!]!) {\n    setNameScripts(blocked: $blocked) {\n      scripts {\n        id\n        name\n        sample\n        enabled\n      }\n      symbols\n      updatedAt\n      updatedBy {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.SetNameScriptsDocument,
    "\n  fragment OfflineScreenFields on OfflineScreen {\n    id\n    state\n    progress\n    errorCode\n    error\n    animated\n    width\n    height\n    durationMs\n    flashing\n    createdAt\n    posterUrl\n    files {\n      height\n      url\n      bytes\n    }\n  }\n": typeof types.OfflineScreenFieldsFragmentDoc,
    "\n  fragment MyOfflineScreensFields on MyOfflineScreens {\n    enabled\n    subscribed\n    twitch\n    kick\n    uploadsLeft\n    current {\n      ...OfflineScreenFields\n    }\n    history {\n      ...OfflineScreenFields\n    }\n    blocked {\n      until\n    }\n    limits {\n      maxBytes\n      minDurationMs\n      maxDurationMs\n      minWidth\n      minHeight\n      maxWidth\n      maxHeight\n      history\n      uploadsPerDay\n      formats\n    }\n  }\n": typeof types.MyOfflineScreensFieldsFragmentDoc,
    "\n  query MyOfflineScreens {\n    myOfflineScreens {\n      ...MyOfflineScreensFields\n    }\n  }\n": typeof types.MyOfflineScreensDocument,
    "\n  mutation SetOfflineScreen($id: String) {\n    setOfflineScreen(id: $id) {\n      ...MyOfflineScreensFields\n    }\n  }\n": typeof types.SetOfflineScreenDocument,
    "\n  mutation SetOfflineScreenPlatforms($twitch: Boolean, $kick: Boolean) {\n    setOfflineScreenPlatforms(twitch: $twitch, kick: $kick) {\n      ...MyOfflineScreensFields\n    }\n  }\n": typeof types.SetOfflineScreenPlatformsDocument,
    "\n  mutation DeleteOfflineScreen($id: String!) {\n    deleteOfflineScreen(id: $id) {\n      ...MyOfflineScreensFields\n    }\n  }\n": typeof types.DeleteOfflineScreenDocument,
    "\n  fragment AdminOfflineScreenFields on AdminOfflineScreen {\n    shown\n    screens\n    current {\n      ...OfflineScreenFields\n    }\n    restriction {\n      id\n      until\n      reason\n      createdAt\n      createdBy {\n        id\n        displayName\n      }\n    }\n  }\n": typeof types.AdminOfflineScreenFieldsFragmentDoc,
    "\n  query AccountOfflineScreen($accountId: String!) {\n    accountOfflineScreen(accountId: $accountId) {\n      ...AdminOfflineScreenFields\n    }\n  }\n": typeof types.AccountOfflineScreenDocument,
    "\n  mutation RemoveAccountOfflineScreen($accountId: String!, $id: String, $reason: String!) {\n    removeAccountOfflineScreen(accountId: $accountId, id: $id, reason: $reason)\n  }\n": typeof types.RemoveAccountOfflineScreenDocument,
    "\n  mutation RestrictOfflineScreenUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {\n    restrictOfflineScreenUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {\n      ...AdminOfflineScreenFields\n    }\n  }\n": typeof types.RestrictOfflineScreenUploadsDocument,
    "\n  mutation LiftOfflineScreenRestriction($accountId: String!) {\n    liftOfflineScreenRestriction(accountId: $accountId) {\n      ...AdminOfflineScreenFields\n    }\n  }\n": typeof types.LiftOfflineScreenRestrictionDocument,
    "\n  query OfflineScreenQueue($tab: OfflineScreenTab!, $after: String, $perPage: Int) {\n    offlineScreenQueue(tab: $tab, after: $after, perPage: $perPage) {\n      next\n      items {\n        id\n        at\n        framesUrl\n        shown\n        openReports\n        reasons\n        sha256\n        blocked\n        account {\n          id\n          displayName\n          avatar\n        }\n        removedBy {\n          id\n          displayName\n        }\n        screen {\n          ...OfflineScreenFields\n        }\n      }\n    }\n  }\n": typeof types.OfflineScreenQueueDocument,
    "\n  query BlockedOfflineScreens {\n    blockedOfflineScreens {\n      total\n      items {\n        sha256\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n": typeof types.BlockedOfflineScreensDocument,
    "\n  mutation LiftOfflineScreenBlock($sha256: String!) {\n    liftOfflineScreenBlock(sha256: $sha256)\n  }\n": typeof types.LiftOfflineScreenBlockDocument,
    "\n  query PersonalLists {\n    hiddenEmotes {\n      emoteId\n    }\n    hiddenCreators {\n      accountId\n    }\n  }\n": typeof types.PersonalListsDocument,
    "\n  query HiddenLists {\n    hiddenEmotes {\n      emoteId\n      hiddenAt\n      emote {\n        ...EmoteFields\n      }\n    }\n    hiddenCreators {\n      accountId\n      hiddenAt\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.HiddenListsDocument,
    "\n  mutation HideEmote($id: String!) {\n    hideEmote(id: $id)\n  }\n": typeof types.HideEmoteDocument,
    "\n  mutation UnhideEmote($id: String!) {\n    unhideEmote(id: $id)\n  }\n": typeof types.UnhideEmoteDocument,
    "\n  mutation HideCreator($accountId: String!) {\n    hideCreator(accountId: $accountId)\n  }\n": typeof types.HideCreatorDocument,
    "\n  mutation UnhideCreator($accountId: String!) {\n    unhideCreator(accountId: $accountId)\n  }\n": typeof types.UnhideCreatorDocument,
    "\n  fragment PlannerFields on PlannerTask {\n    id title notes milestone assigneeId assigneeName deadline status revision\n  }\n": typeof types.PlannerFieldsFragmentDoc,
    "\n  query PlannerTasks {\n    plannerTasks { ...PlannerFields }\n  }\n": typeof types.PlannerTasksDocument,
    "\n  mutation SavePlannerTask($input: PlannerTaskInput!, $id: String, $revision: Int) {\n    savePlannerTask(input: $input, id: $id, revision: $revision) { ...PlannerFields }\n  }\n": typeof types.SavePlannerTaskDocument,
    "\n  mutation DeletePlannerTask($id: String!, $revision: Int!) {\n    deletePlannerTask(id: $id, revision: $revision) { ...PlannerFields }\n  }\n": typeof types.DeletePlannerTaskDocument,
    "\n  query AccountRoles($accountId: String!) {\n    accountRoles(accountId: $accountId) {\n      id\n      name\n      position\n      color\n    }\n  }\n": typeof types.AccountRolesDocument,
    "\n  query AccountEditors($accountId: String) {\n    accountEditors(accountId: $accountId) {\n      ...AccountEditorFields\n    }\n  }\n": typeof types.AccountEditorsDocument,
    "\n  query EditorOf {\n    editorOf {\n      account {\n        id\n        displayName\n        avatar\n      }\n      permissions\n      allSets\n    }\n  }\n": typeof types.EditorOfDocument,
    "\n  query AccountSets($accountId: String!) {\n    accountSets(accountId: $accountId, preview: 12) {\n      id\n      name\n      kind\n      capacity\n      slotsUsed\n      active\n      preview {\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": typeof types.AccountSetsDocument,
    "\n  query ProfileMine {\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n    }\n    mySets {\n      ...SetFields\n    }\n  }\n": typeof types.ProfileMineDocument,
    "\n  query ProfileEdited {\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n    editorSets {\n      ...SetFields\n    }\n  }\n": typeof types.ProfileEditedDocument,
    "\n  fragment ReportedPictureFields on ReportedPicture {\n    sha256\n    current\n    blocked\n    account {\n      id\n      displayName\n      avatar\n    }\n    picture {\n      id\n      state\n      animated\n      width\n      height\n      createdAt\n      files {\n        ...AvatarFiles\n      }\n    }\n  }\n": typeof types.ReportedPictureFieldsFragmentDoc,
    "\n  fragment ReportFields on Report {\n    id\n    kind\n    reason\n    reporterId\n    state\n    resolution\n    createdAt\n    resolvedAt\n    emote {\n      ...EmoteFields\n    }\n    picture {\n      ...ReportedPictureFields\n    }\n    offlineScreen {\n      ...OfflineScreenFields\n    }\n  }\n": typeof types.ReportFieldsFragmentDoc,
    "\n  query ReportQueue($page: Int, $perPage: Int) {\n    reportQueue(page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        kind\n        reason\n        reporterId\n        state\n        createdAt\n        emote {\n          ...EmoteFields\n        }\n        sameFile {\n          id\n          name\n          state\n          deleted\n          owner {\n            id\n            displayName\n          }\n        }\n        picture {\n          ...ReportedPictureFields\n        }\n        offlineScreen {\n          ...OfflineScreenFields\n        }\n      }\n    }\n  }\n": typeof types.ReportQueueDocument,
    "\n  mutation ResolveReport($id: String!, $action: ReportAction!, $note: String, $seenName: String, $seenTags: [String!]) {\n    resolveReport(id: $id, action: $action, note: $note, seenName: $seenName, seenTags: $seenTags) {\n      id\n      state\n    }\n  }\n": typeof types.ResolveReportDocument,
    "\n  mutation ReportPicture($accountId: String!, $reason: String!) {\n    reportPicture(accountId: $accountId, reason: $reason) {\n      id\n    }\n  }\n": typeof types.ReportPictureDocument,
    "\n  query BlockedEmoteFiles($sha256: String, $page: Int, $perPage: Int) {\n    blockedEmoteFiles(sha256: $sha256, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        sha256\n        reason\n        emoteId\n        emoteName\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n": typeof types.BlockedEmoteFilesDocument,
    "\n  mutation LiftEmoteFileBlock($id: String!, $reason: String) {\n    liftEmoteFileBlock(id: $id, reason: $reason)\n  }\n": typeof types.LiftEmoteFileBlockDocument,
    "\n  mutation ReviewEmotes($ids: [String!]!, $verdict: ReviewVerdict!, $visibility: EmoteVisibility, $reason: String, $seen: [SeenEmote!]) {\n    reviewEmotes(ids: $ids, verdict: $verdict, visibility: $visibility, reason: $reason, seen: $seen) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": typeof types.ReviewEmotesDocument,
    "\n  mutation ReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {\n    reviewApprovals(ids: $ids, input: $input, seen: $seen, idempotencyKey: $idempotencyKey) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": typeof types.ReviewApprovalsDocument,
    "\n  mutation RequeueEmotes($ids: [String!]!) {\n    requeueEmotes(ids: $ids) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": typeof types.RequeueEmotesDocument,
    "\n  mutation SetEmoteFlags($id: String!, $input: EmoteFlagsInput!) {\n    setEmoteFlags(id: $id, input: $input) {\n      ...EmoteFields\n    }\n  }\n": typeof types.SetEmoteFlagsDocument,
    "\n  mutation DismissReports($ids: [String!]!, $note: String) {\n    dismissReports(ids: $ids, note: $note) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": typeof types.DismissReportsDocument,
    "\n  query EmoteDuplicates($emoteId: String!) {\n    emoteDuplicates(emoteId: $emoteId) {\n      sameFile\n      similarity\n      picture\n      emote {\n        ...EmoteFields\n      }\n    }\n  }\n": typeof types.EmoteDuplicatesDocument,
    "\n  query ReviewReasons {\n    reviewReasons\n  }\n": typeof types.ReviewReasonsDocument,
    "\n  mutation SetReviewReasons($reasons: [String!]!) {\n    setReviewReasons(reasons: $reasons)\n  }\n": typeof types.SetReviewReasonsDocument,
    "\n  query AccountsByLogin($logins: [String!]!) {\n    accountsByLogin(logins: $logins) {\n      login\n      problem\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.AccountsByLoginDocument,
    "\n  query EmotesWithSameFile($sha256: String!) {\n    emotesWithSameFile(sha256: $sha256) {\n      id\n      name\n      owner {\n        id\n        displayName\n      }\n    }\n  }\n": typeof types.EmotesWithSameFileDocument,
    "\n  query AdminCounts($review: Boolean!, $reports: Boolean!, $personal: Boolean!, $bugs: Boolean!, $screens: Boolean!) {\n    reviewQueue(page: 1, perPage: 1) @include(if: $review) {\n      total\n      counts {\n        personal\n      }\n    }\n    personalQueue: reviewQueue(page: 1, perPage: 1, filter: { tab: PERSONAL }) @include(if: $personal) {\n      total\n    }\n    reportQueue(page: 1, perPage: 1) @include(if: $reports) {\n      total\n    }\n    bugReportCounts @include(if: $bugs) {\n      open\n      inProgress\n    }\n    reportedOfflineScreens @include(if: $screens)\n    globalSet {\n      id\n    }\n  }\n": typeof types.AdminCountsDocument,
    "\n  query ReviewQueue($page: Int, $perPage: Int, $filter: ReviewQueueFilter, $order: ReviewQueueOrder) {\n    reviewQueue(page: $page, perPage: $perPage, filter: $filter, order: $order) {\n      total\n      counts {\n        pending\n        public\n        limited\n        personal\n      }\n      subscriberIds\n      items {\n        ...EmoteFields\n        uploadCountry\n        uploadRegion\n        nameScript\n        frameCount\n      }\n    }\n  }\n": typeof types.ReviewQueueDocument,
    "\n  query ReviewQueueFacets($filter: ReviewQueueFilter) {\n    reviewQueueFacets(filter: $filter) {\n      regions {\n        key\n        count\n      }\n      countries {\n        key\n        count\n      }\n      scripts {\n        key\n        count\n      }\n    }\n  }\n": typeof types.ReviewQueueFacetsDocument,
    "\n  mutation Approve($id: String!, $visibility: EmoteVisibility, $seenName: String, $seenTags: [String!]) {\n    approveEmote(id: $id, visibility: $visibility, seenName: $seenName, seenTags: $seenTags) {\n      id\n      state\n      visibility\n    }\n  }\n": typeof types.ApproveDocument,
    "\n  query EmoteHistory($emoteId: String!) {\n    emoteHistory(emoteId: $emoteId) {\n      id\n      actorId\n      action\n      before\n      after\n      createdAt\n    }\n  }\n": typeof types.EmoteHistoryDocument,
    "\n  query EmoteNotes($emoteId: String!) {\n    emoteNotes(emoteId: $emoteId) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": typeof types.EmoteNotesDocument,
    "\n  mutation AddEmoteNote($emoteId: String!, $body: String!) {\n    addEmoteNote(emoteId: $emoteId, body: $body) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": typeof types.AddEmoteNoteDocument,
    "\n  mutation DeleteEmoteNote($id: String!) {\n    deleteEmoteNote(id: $id)\n  }\n": typeof types.DeleteEmoteNoteDocument,
    "\n  query ReviewUploaderNames($accountIds: [String!]!) {\n    accountCosmetics(accountIds: $accountIds, withNameColor: true) {\n      accountId\n      paint {\n        ...PaintFields\n      }\n      nameColor\n    }\n  }\n": typeof types.ReviewUploaderNamesDocument,
    "\n  query MyKarma {\n    myKarma {\n      ...KarmaFields\n    }\n  }\n": typeof types.MyKarmaDocument,
    "\n  query AccountKarma($accountId: String!) {\n    accountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n  }\n": typeof types.AccountKarmaDocument,
    "\n  mutation ResetAccountKarma($accountId: String!) {\n    resetAccountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n  }\n": typeof types.ResetAccountKarmaDocument,
    "\n  fragment KarmaHistoryFields on KarmaHistory {\n    events {\n      at\n      kind\n      delta\n      pointsAfter\n      streakAfter\n      emoteId\n      emoteName\n      derived\n    }\n    series {\n      at\n      points\n    }\n  }\n": typeof types.KarmaHistoryFieldsFragmentDoc,
    "\n  query MyKarmaHistory($first: Int) {\n    myKarma {\n      ...KarmaFields\n    }\n    myKarmaHistory(first: $first) {\n      ...KarmaHistoryFields\n    }\n  }\n": typeof types.MyKarmaHistoryDocument,
    "\n  query AccountKarmaHistory($accountId: String!, $first: Int) {\n    accountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n    accountKarmaHistory(accountId: $accountId, first: $first) {\n      ...KarmaHistoryFields\n    }\n  }\n": typeof types.AccountKarmaHistoryDocument,
    "\n  fragment KarmaFields on UploaderKarma {\n    points\n    streak\n    nextApprovalAdds\n    threshold\n    floor\n    instantApproval\n    lastApprovedAt\n    nextDecayAt\n    paused\n  }\n": typeof types.KarmaFieldsFragmentDoc,
    "\n  query AccountInstantApproval($accountId: String!) {\n    accountInstantApproval(accountId: $accountId) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": typeof types.AccountInstantApprovalDocument,
    "\n  mutation SetInstantApproval($accountId: String!, $enabled: Boolean!) {\n    setInstantApproval(accountId: $accountId, enabled: $enabled) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": typeof types.SetInstantApprovalDocument,
    "\n  fragment RoleFields on Role {\n    id\n    name\n    description\n    position\n    permissions\n    denies\n    public\n    invisible\n    color\n    builtIn\n    locked\n    editable\n    movable\n    lockable\n    assignable\n  }\n": typeof types.RoleFieldsFragmentDoc,
    "\n  query Roles {\n    roles {\n      ...RoleFields\n    }\n    permissions\n  }\n": typeof types.RolesDocument,
    "\n  fragment RoleLimitFields on RoleLimit {\n    key\n    group\n    default\n    max\n    windowSeconds\n    value\n  }\n": typeof types.RoleLimitFieldsFragmentDoc,
    "\n  query LimitDefaults {\n    limitDefaults {\n      ...RoleLimitFields\n    }\n  }\n": typeof types.LimitDefaultsDocument,
    "\n  query RoleLimits($id: String!) {\n    roleLimits(id: $id) {\n      ...RoleLimitFields\n    }\n  }\n": typeof types.RoleLimitsDocument,
    "\n  mutation SetRoleLimits($id: String!, $limits: [RoleLimitInput!]!) {\n    setRoleLimits(id: $id, limits: $limits) {\n      ...RoleLimitFields\n    }\n  }\n": typeof types.SetRoleLimitsDocument,
    "\n  query UploadQuota($ownerId: String) {\n    uploadQuota(ownerId: $ownerId) {\n      accountId\n      pending\n      pendingMax\n      uploadsThisHour\n      uploadsPerHour\n      maxBytes\n      maxSide\n      maxFrames\n      maxFps\n      maxAspect\n      maxTall\n      instantApproval\n    }\n  }\n": typeof types.UploadQuotaDocument,
    "\n  fragment MediaLimitFields on MediaLimits {\n    maxBytes\n    maxSide\n    maxFrames\n    maxFps\n    maxTotalPixels\n    maxDurationMs\n    minSide\n    maxAspect\n    maxTall\n    maxServedSide\n  }\n": typeof types.MediaLimitFieldsFragmentDoc,
    "\n  query PublicLimits {\n    limits {\n      emote { ...MediaLimitFields }\n      badge { ...MediaLimitFields }\n      paint { ...MediaLimitFields }\n      names {\n        emote { min max }\n        set { min max }\n        badge { min max }\n        paint { min max }\n        tooltip { min max }\n      }\n      tags { max maxLen }\n      rates { key count windowSeconds }\n      account { key default effective windowSeconds }\n    }\n  }\n": typeof types.PublicLimitsDocument,
    "\n  mutation CreateRole($input: CreateRoleInput!) {\n    createRole(input: $input) {\n      ...RoleFields\n    }\n  }\n": typeof types.CreateRoleDocument,
    "\n  mutation UpdateRole($id: String!, $input: UpdateRoleInput!) {\n    updateRole(id: $id, input: $input) {\n      ...RoleFields\n    }\n  }\n": typeof types.UpdateRoleDocument,
    "\n  mutation SetRoleLocked($id: String!, $locked: Boolean!) {\n    setRoleLocked(id: $id, locked: $locked) {\n      ...RoleFields\n    }\n  }\n": typeof types.SetRoleLockedDocument,
    "\n  mutation DeleteRole($id: String!) {\n    deleteRole(id: $id)\n  }\n": typeof types.DeleteRoleDocument,
    "\n  query QuickSearch($query: String!, $includeDeleted: Boolean) {\n    quickSearch(query: $query, includeDeleted: $includeDeleted) {\n      emotes {\n        ...EmoteFields\n      }\n      users {\n        account {\n          id\n          displayName\n          avatar\n        }\n        identities {\n          platform\n          login\n          displayName\n        }\n      }\n    }\n  }\n": typeof types.QuickSearchDocument,
    "\n  query EditableChannels {\n    myEditableChannels {\n      role\n      channel {\n        platform\n        login\n        account {\n          id\n          displayName\n          avatar\n        }\n      }\n      onlySets {\n        id\n        name\n      }\n    }\n  }\n": typeof types.EditableChannelsDocument,
    "\n  fragment SeasonFields on Season {\n    id\n    key\n    name\n    defaultStart\n    defaultEnd\n    moving\n    retired\n    years {\n      year\n      startsOn\n      endsOn\n    }\n  }\n": typeof types.SeasonFieldsFragmentDoc,
    "\n  fragment SeasonalLinkFields on SeasonalLink {\n    id\n    state\n    season {\n      ...SeasonFields\n    }\n    version {\n      ...EmoteFields\n    }\n    original {\n      ...EmoteFields\n    }\n    familyId\n    similarity\n    needsSecond\n    nearIdentical\n    source\n    creator {\n      id\n      displayName\n      avatar\n    }\n    firstReviewer {\n      id\n      displayName\n      avatar\n    }\n    firstReviewedAt\n    secondReviewer {\n      id\n      displayName\n      avatar\n    }\n    decidedBy {\n      id\n      displayName\n      avatar\n    }\n    decidedAt\n    reason\n    pulledAt\n    openReports\n    versionListed\n    fileChanged\n    served\n    createdAt\n    queuedAt\n  }\n": typeof types.SeasonalLinkFieldsFragmentDoc,
    "\n  fragment EmoteFamilyFields on EmoteFamily {\n    id\n    members {\n      ...EmoteFields\n    }\n  }\n": typeof types.EmoteFamilyFieldsFragmentDoc,
    "\n  query Seasons($includeRetired: Boolean! = false) {\n    seasons(includeRetired: $includeRetired) {\n      ...SeasonFields\n    }\n  }\n": typeof types.SeasonsDocument,
    "\n  query EmoteSeasonal($id: String!) {\n    emoteSeasonal(id: $id) {\n      versions {\n        linkId\n        season {\n          ...SeasonFields\n        }\n        emote {\n          ...EmoteFields\n        }\n      }\n      versionOf {\n        linkId\n        season {\n          ...SeasonFields\n        }\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": typeof types.EmoteSeasonalDocument,
    "\n  query SeasonalPermit {\n    seasonalPermit {\n      allowed\n      code\n      message\n      reviewer\n      allowedFrom\n    }\n  }\n": typeof types.SeasonalPermitDocument,
    "\n  mutation SuggestSeasonalVersion($input: SuggestSeasonalInput!) {\n    suggestSeasonalVersion(input: $input) {\n      id\n      state\n    }\n  }\n": typeof types.SuggestSeasonalVersionDocument,
    "\n  mutation ReportSeasonalLink($id: String!, $reason: String!) {\n    reportSeasonalLink(id: $id, reason: $reason)\n  }\n": typeof types.ReportSeasonalLinkDocument,
    "\n  query SeasonalQueue($section: SeasonalQueueSection! = PENDING, $page: Int! = 1, $perPage: Int! = 50) {\n    seasonalQueue(section: $section, page: $page, perPage: $perPage) {\n      total\n      page\n      perPage\n      items {\n        ...SeasonalLinkFields\n      }\n    }\n  }\n": typeof types.SeasonalQueueDocument,
    "\n  query SeasonalLink($id: String!) {\n    seasonalLink(id: $id) {\n      link {\n        ...SeasonalLinkFields\n      }\n      family {\n        ...EmoteFamilyFields\n      }\n      reports {\n        id\n        reporter {\n          id\n          displayName\n          avatar\n        }\n        reason\n        state\n        createdAt\n        resolvedAt\n      }\n      otherLinks {\n        ...SeasonalLinkFields\n      }\n    }\n  }\n": typeof types.SeasonalLinkDocument,
    "\n  query SeasonalCounts {\n    seasonalCounts {\n      pending\n      secondApproval\n      reported\n    }\n  }\n": typeof types.SeasonalCountsDocument,
    "\n  mutation ApproveSeasonalLink($id: String!) {\n    approveSeasonalLink(id: $id) {\n      ...SeasonalLinkFields\n    }\n  }\n": typeof types.ApproveSeasonalLinkDocument,
    "\n  mutation RejectSeasonalLink($id: String!, $reason: String) {\n    rejectSeasonalLink(id: $id, reason: $reason) {\n      ...SeasonalLinkFields\n    }\n  }\n": typeof types.RejectSeasonalLinkDocument,
    "\n  mutation UpdateSeasonalLink($id: String!, $input: SeasonalLinkChange!) {\n    updateSeasonalLink(id: $id, input: $input) {\n      ...SeasonalLinkFields\n    }\n  }\n": typeof types.UpdateSeasonalLinkDocument,
    "\n  mutation KeepSeasonalLink($id: String!) {\n    keepSeasonalLink(id: $id) {\n      ...SeasonalLinkFields\n    }\n  }\n": typeof types.KeepSeasonalLinkDocument,
    "\n  query EmoteFamily($emoteId: String!) {\n    emoteFamily(emoteId: $emoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n": typeof types.EmoteFamilyDocument,
    "\n  query EmoteFamilySuggestions($emoteId: String!) {\n    emoteFamilySuggestions(emoteId: $emoteId) {\n      similarity\n      sameFile\n      emote {\n        ...EmoteFields\n      }\n    }\n  }\n": typeof types.EmoteFamilySuggestionsDocument,
    "\n  mutation AddEmoteFamilyMember($emoteId: String!, $memberId: String!) {\n    addEmoteFamilyMember(emoteId: $emoteId, memberId: $memberId) {\n      ...EmoteFamilyFields\n    }\n  }\n": typeof types.AddEmoteFamilyMemberDocument,
    "\n  mutation RemoveEmoteFamilyMember($emoteId: String!) {\n    removeEmoteFamilyMember(emoteId: $emoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n": typeof types.RemoveEmoteFamilyMemberDocument,
    "\n  mutation MergeEmoteFamilies($intoEmoteId: String!, $fromEmoteId: String!) {\n    mergeEmoteFamilies(intoEmoteId: $intoEmoteId, fromEmoteId: $fromEmoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n": typeof types.MergeEmoteFamiliesDocument,
    "\n  mutation CreateSeason($input: SeasonInput!) {\n    createSeason(input: $input) {\n      ...SeasonFields\n    }\n  }\n": typeof types.CreateSeasonDocument,
    "\n  mutation UpdateSeason($id: String!, $input: SeasonUpdate!) {\n    updateSeason(id: $id, input: $input) {\n      ...SeasonFields\n    }\n  }\n": typeof types.UpdateSeasonDocument,
    "\n  mutation SetSeasonYear($id: String!, $year: Int!, $startsOn: String!, $endsOn: String!) {\n    setSeasonYear(id: $id, year: $year, startsOn: $startsOn, endsOn: $endsOn) {\n      ...SeasonFields\n    }\n  }\n": typeof types.SetSeasonYearDocument,
    "\n  mutation ClearSeasonYear($id: String!, $year: Int!) {\n    clearSeasonYear(id: $id, year: $year) {\n      ...SeasonFields\n    }\n  }\n": typeof types.ClearSeasonYearDocument,
    "\n  mutation DeleteSeason($id: String!) {\n    deleteSeason(id: $id)\n  }\n": typeof types.DeleteSeasonDocument,
    "\n  fragment SetFields on EmoteSet {\n    id\n    name\n    kind\n    isDefault\n    isExtra\n    visibility\n    capacity\n    slotsUsed\n    owner {\n      id\n      displayName\n      avatar\n    }\n  }\n": typeof types.SetFieldsFragmentDoc,
    "\n  query MySets {\n    mySets {\n      ...SetFields\n    }\n    editorSets {\n      ...SetFields\n    }\n    editorOf {\n      account {\n        id\n        displayName\n      }\n      permissions\n    }\n  }\n": typeof types.MySetsDocument,
    "\n  query MySetMembers {\n    mySets {\n      id\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n    editorSets {\n      id\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n": typeof types.MySetMembersDocument,
    "\n  query SetEmotes($id: String!, $query: String, $page: Int, $perPage: Int) {\n    setEmotes(id: $id, query: $query, page: $page, perPage: $perPage) {\n      total\n      items {\n        name\n        zeroWidth\n        addedAt\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": typeof types.SetEmotesDocument,
    "\n  query SetSlots($id: String!, $page: Int, $perPage: Int) {\n    set(id: $id) {\n      id\n      capacity\n      slotsUsed\n    }\n    setEmotes(id: $id, page: $page, perPage: $perPage) {\n      total\n      items {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n": typeof types.SetSlotsDocument,
    "\n  mutation CreateSet($input: CreateSetInput!) {\n    createSet(input: $input) {\n      id\n    }\n  }\n": typeof types.CreateSetDocument,
    "\n  mutation UpdateSet($id: String!, $input: UpdateSetInput!) {\n    updateSet(id: $id, input: $input) {\n      id\n      name\n      visibility\n      capacity\n      capacityOverride\n      tags\n    }\n  }\n": typeof types.UpdateSetDocument,
    "\n  mutation DeleteSet($id: String!) {\n    deleteSet(id: $id)\n  }\n": typeof types.DeleteSetDocument,
    "\n  query SetCapacityRange($id: String!) {\n    setCapacityRange(id: $id) {\n      min\n      max\n      ownerMax\n      used\n      staff\n      unlocked\n    }\n  }\n": typeof types.SetCapacityRangeDocument,
    "\n  query SetMenu($id: String!) {\n    setCapacityRange(id: $id) {\n      min\n      max\n      ownerMax\n      used\n      staff\n      unlocked\n    }\n    editorOf {\n      account {\n        id\n      }\n      permissions\n      allSets\n      setIds\n    }\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n  }\n": typeof types.SetMenuDocument,
    "\n  mutation AddSetEmote($setId: String!, $emoteId: String!, $input: AddSetEmoteInput) {\n    addSetEmote(setId: $setId, emoteId: $emoteId, input: $input) {\n      name\n    }\n  }\n": typeof types.AddSetEmoteDocument,
    "\n  mutation UpdateSetEmote($setId: String!, $emoteId: String!, $name: String, $input: UpdateSetEmoteInput!) {\n    updateSetEmote(setId: $setId, emoteId: $emoteId, name: $name, input: $input) {\n      name\n      zeroWidth\n    }\n  }\n": typeof types.UpdateSetEmoteDocument,
    "\n  mutation RemoveSetEmote($setId: String!, $emoteId: String!, $name: String) {\n    removeSetEmote(setId: $setId, emoteId: $emoteId, name: $name)\n  }\n": typeof types.RemoveSetEmoteDocument,
    "\n  mutation RemoveSetEditor($setId: String!, $accountId: String!) {\n    removeSetEditor(setId: $setId, accountId: $accountId)\n  }\n": typeof types.RemoveSetEditorDocument,
    "\n  query SetHistory($setId: String!) {\n    setHistory(setId: $setId) {\n      version\n      actions { actorId actorName action name nextName at }\n      snapshots { at total added removed unavailable }\n    }\n  }\n": typeof types.SetHistoryDocument,
    "\n  mutation RestoreSetSnapshot($setId: String!, $at: String!, $expectedVersion: String!) {\n    restoreSetSnapshot(setId: $setId, at: $at, expectedVersion: $expectedVersion)\n  }\n": typeof types.RestoreSetSnapshotDocument,
    "\n  fragment SetSchedulesFields on SetSchedules {\n    schedules {\n      id\n      setId\n      setName\n      kind\n      timeZone\n      startsAt\n      endsAt\n      days\n      startTime\n      endTime\n    }\n    activeSetId\n    activeSetName\n    runningId\n    returnSetId\n    next {\n      at\n      starts\n      setId\n      setName\n    }\n  }\n": typeof types.SetSchedulesFieldsFragmentDoc,
    "\n  query ChannelSetSchedules($platform: Platform!, $id: String!) {\n    channelSetSchedules(platform: $platform, id: $id) {\n      ...SetSchedulesFields\n    }\n  }\n": typeof types.ChannelSetSchedulesDocument,
    "\n  mutation AddSetSchedule($platform: Platform!, $id: String!, $input: SetScheduleInput!) {\n    addSetSchedule(platform: $platform, id: $id, input: $input) {\n      ...SetSchedulesFields\n    }\n  }\n": typeof types.AddSetScheduleDocument,
    "\n  mutation RemoveSetSchedule($platform: Platform!, $id: String!, $scheduleId: String!) {\n    removeSetSchedule(platform: $platform, id: $id, scheduleId: $scheduleId) {\n      ...SetSchedulesFields\n    }\n  }\n": typeof types.RemoveSetScheduleDocument,
    "\n  fragment SetThemesFields on SetThemes {\n    setId\n    themes {\n      id\n      name\n      season {\n        ...SeasonFields\n      }\n      automatic\n      timeZone\n      versions\n      runningUntil\n    }\n    activeId\n    endsWithSeason\n  }\n": typeof types.SetThemesFieldsFragmentDoc,
    "\n  query SetThemes($setId: String!) {\n    setThemes(setId: $setId) {\n      ...SetThemesFields\n    }\n  }\n": typeof types.SetThemesDocument,
    "\n  query SetThemeSlots($themeId: String!) {\n    setThemeSlots(themeId: $themeId) {\n      name\n      emote {\n        ...EmoteFields\n      }\n      version {\n        ...EmoteFields\n      }\n      suggestions {\n        ...EmoteFields\n      }\n    }\n  }\n": typeof types.SetThemeSlotsDocument,
    "\n  mutation CreateSetTheme($setId: String!, $season: String, $name: String) {\n    createSetTheme(setId: $setId, season: $season, name: $name) {\n      ...SetThemesFields\n    }\n  }\n": typeof types.CreateSetThemeDocument,
    "\n  mutation UpdateSetTheme($id: String!, $name: String, $automatic: Boolean, $timeZone: String) {\n    updateSetTheme(id: $id, name: $name, automatic: $automatic, timeZone: $timeZone) {\n      ...SetThemesFields\n    }\n  }\n": typeof types.UpdateSetThemeDocument,
    "\n  mutation SwitchSetTheme($setId: String!, $themeId: String, $untilSeasonEnds: Boolean!) {\n    switchSetTheme(setId: $setId, themeId: $themeId, untilSeasonEnds: $untilSeasonEnds) {\n      ...SetThemesFields\n    }\n  }\n": typeof types.SwitchSetThemeDocument,
    "\n  mutation PickSetThemeVersion($themeId: String!, $name: String!, $emoteId: String) {\n    pickSetThemeVersion(themeId: $themeId, name: $name, emoteId: $emoteId) {\n      ...SetThemesFields\n    }\n  }\n": typeof types.PickSetThemeVersionDocument,
    "\n  mutation DeleteSetTheme($id: String!) {\n    deleteSetTheme(id: $id) {\n      ...SetThemesFields\n    }\n  }\n": typeof types.DeleteSetThemeDocument,
    "\n  query PublicSet($id: String!, $emotesUpTo: Int) {\n    set(id: $id, emotesUpTo: $emotesUpTo) {\n      id\n      name\n      kind\n      isDefault\n      isExtra\n      visibility\n      capacity\n      capacityOverride\n      slotsUsed\n      tags\n      createdAt\n      version\n      owner {\n        id\n        displayName\n        avatar\n      }\n      emotes {\n        name\n        zeroWidth\n        addedAt\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": typeof types.PublicSetDocument,
    "\n  query SetChanges($id: String!, $since: Int!) {\n    setChanges(id: $id, since: $since) {\n      version\n      full\n      removedNames\n      added {\n        ...SetMemberFields\n      }\n      renamed {\n        ...SetMemberFields\n      }\n      updated {\n        ...SetMemberFields\n      }\n    }\n  }\n": typeof types.SetChangesDocument,
    "\n  fragment SetMemberFields on SetEmote {\n    name\n    zeroWidth\n    addedAt\n    emote {\n      ...EmoteFields\n    }\n  }\n": typeof types.SetMemberFieldsFragmentDoc,
    "\n  query SetEditors($id: String!) {\n    setEditors(setId: $id) {\n      id\n      displayName\n      avatar\n    }\n  }\n": typeof types.SetEditorsDocument,
    "\n  query SetNameClashes($id: String!) {\n    setNameClashes(setId: $id) {\n      channel\n      checked\n      unavailable\n      note\n      clashes {\n        name\n        emote {\n          name\n          emote {\n            ...EmoteFields\n          }\n        }\n        sources {\n          provider\n          scope\n        }\n      }\n    }\n  }\n": typeof types.SetNameClashesDocument,
    "\n  mutation CloneSet($id: String!, $name: String, $visibility: SetVisibility) {\n    cloneSet(id: $id, name: $name, visibility: $visibility) {\n      copied\n      skipped\n      set {\n        id\n        name\n      }\n    }\n  }\n": typeof types.CloneSetDocument,
    "\n  fragment ShopItemFields on ShopItem {\n    id\n    name\n    description\n    priceCents\n    currency\n    polarProductId\n    badges {\n      ...BadgeFields\n    }\n    paints {\n      ...PaintFields\n    }\n    subscriptionDays\n    activeFrom\n    activeTo\n    stockLimit\n    stockLeft\n    visible\n    sortOrder\n    available\n    owned\n    deleted\n  }\n": typeof types.ShopItemFieldsFragmentDoc,
    "\n  query ShopItems($all: Boolean) {\n    shopItems(all: $all) {\n      ...ShopItemFields\n    }\n  }\n": typeof types.ShopItemsDocument,
    "\n  fragment ShopLayoutFields on ShopLayout {\n    version\n    rest\n    rows {\n      height\n      blocks {\n        width\n        columns\n        itemIds\n      }\n    }\n  }\n": typeof types.ShopLayoutFieldsFragmentDoc,
    "\n  query ShopLayout($all: Boolean) {\n    shopLayout(all: $all) {\n      ...ShopLayoutFields\n    }\n  }\n": typeof types.ShopLayoutDocument,
    "\n  mutation SaveShopLayout($input: ShopLayoutInput!) {\n    saveShopLayout(input: $input) {\n      ...ShopLayoutFields\n    }\n  }\n": typeof types.SaveShopLayoutDocument,
    "\n  query ShopItem($id: String!) {\n    shopItem(id: $id) {\n      ...ShopItemFields\n    }\n  }\n": typeof types.ShopItemDocument,
    "\n  fragment ShopBannerFields on ShopBanner {\n    text\n    linkUrl\n    tone\n    version\n    enabled\n    startsAt\n    endsAt\n  }\n": typeof types.ShopBannerFieldsFragmentDoc,
    "\n  query ShopStatus {\n    shopStatus {\n      paused\n      banner {\n        ...ShopBannerFields\n      }\n    }\n  }\n": typeof types.ShopStatusDocument,
    "\n  fragment ShopSettingsFields on ShopSettings {\n    paused\n    pausedAt\n    banner {\n      ...ShopBannerFields\n    }\n    bannerLive\n    updatedAt\n    updatedBy {\n      id\n      displayName\n    }\n  }\n": typeof types.ShopSettingsFieldsFragmentDoc,
    "\n  query ShopSettings {\n    shopSettings {\n      ...ShopSettingsFields\n    }\n  }\n": typeof types.ShopSettingsDocument,
    "\n  mutation SetShopPaused($paused: Boolean!) {\n    setShopPaused(paused: $paused) {\n      ...ShopSettingsFields\n    }\n  }\n": typeof types.SetShopPausedDocument,
    "\n  mutation SetShopBanner($input: ShopBannerInput) {\n    setShopBanner(input: $input) {\n      ...ShopSettingsFields\n    }\n  }\n": typeof types.SetShopBannerDocument,
    "\n  fragment OrderFields on Order {\n    id\n    buyer {\n      id\n      displayName\n      avatar\n    }\n    recipient {\n      id\n      displayName\n      avatar\n    }\n    gift\n    itemId\n    itemName\n    status\n    amountCents\n    currency\n    paidTotalCents\n    paidCurrency\n    refundReason\n    createdAt\n    paidAt\n    refundedAt\n    failedAt\n    cart\n    soldOut\n    lines {\n      id\n      itemId\n      itemName\n      amountCents\n      status\n      unfulfilledReason\n      refundReason\n      refundedAt\n      gift\n      recipient {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.OrderFieldsFragmentDoc,
    "\n  mutation StartCheckout($itemId: String!, $recipient: RecipientInput, $idempotencyKey: String) {\n    startCheckout(itemId: $itemId, recipient: $recipient, idempotencyKey: $idempotencyKey) {\n      order {\n        ...OrderFields\n      }\n      transactionId\n      checkoutUrl\n      environment\n      provider\n    }\n  }\n": typeof types.StartCheckoutDocument,
    "\n  mutation StartCartCheckout($lines: [CartLineInput!]!, $idempotencyKey: String) {\n    startCartCheckout(lines: $lines, idempotencyKey: $idempotencyKey) {\n      order {\n        ...OrderFields\n      }\n      transactionId\n      checkoutUrl\n      environment\n      provider\n    }\n  }\n": typeof types.StartCartCheckoutDocument,
    "\n  query CartGiftCheck($lines: [CartLineInput!]!) {\n    cartGiftCheck(lines: $lines) {\n      itemId\n      recipientId\n      canReceive\n      owned\n      recipient {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": typeof types.CartGiftCheckDocument,
    "\n  query Order($id: String!) {\n    order(id: $id) {\n      ...OrderFields\n    }\n  }\n": typeof types.OrderDocument,
    "\n  query MyOrders($page: Int, $perPage: Int) {\n    myOrders(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...OrderFields\n      }\n    }\n  }\n": typeof types.MyOrdersDocument,
    "\n  mutation RedeemCode($code: String!, $idempotencyKey: String) {\n    redeemCode(code: $code, idempotencyKey: $idempotencyKey) {\n      name\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      subscriptionDays\n      subscriptionEndsAt\n      checkout {\n        transactionId\n        checkoutUrl\n        environment\n        heldUntil\n        renews\n        provider\n        plan\n        freeUntil\n        replaces\n      }\n    }\n  }\n": typeof types.RedeemCodeDocument,
    "\n  mutation CreateShopItem($input: ShopItemInput!) {\n    createShopItem(input: $input) {\n      ...ShopItemFields\n    }\n  }\n": typeof types.CreateShopItemDocument,
    "\n  mutation UpdateShopItem($id: String!, $input: ShopItemInput!) {\n    updateShopItem(id: $id, input: $input) {\n      ...ShopItemFields\n    }\n  }\n": typeof types.UpdateShopItemDocument,
    "\n  mutation DeleteShopItem($id: String!) {\n    deleteShopItem(id: $id)\n  }\n": typeof types.DeleteShopItemDocument,
    "\n  mutation ArrangeShopItems($ids: [String!]!) {\n    arrangeShopItems(ids: $ids) {\n      ...ShopItemFields\n    }\n  }\n": typeof types.ArrangeShopItemsDocument,
    "\n  query AdminOrders($status: OrderStatus, $accountId: String, $itemId: String, $page: Int, $perPage: Int) {\n    orders(status: $status, accountId: $accountId, itemId: $itemId, page: $page, perPage: $perPage) {\n      total\n      items {\n        ...OrderFields\n        provider\n        providerTransactionId\n        refundRejectedAt\n      }\n    }\n  }\n": typeof types.AdminOrdersDocument,
    "\n  mutation RefundOrder($id: String!, $reason: String!) {\n    refundOrder(id: $id, reason: $reason) {\n      ...OrderFields\n      provider\n      providerTransactionId\n      refundRejectedAt\n    }\n  }\n": typeof types.RefundOrderDocument,
    "\n  mutation RefundOrderLine($orderId: String!, $lineId: String!, $reason: String!) {\n    refundOrderLine(orderId: $orderId, lineId: $lineId, reason: $reason) {\n      ...OrderFields\n      provider\n      providerTransactionId\n      refundRejectedAt\n    }\n  }\n": typeof types.RefundOrderLineDocument,
    "\n  fragment CodeBatchFields on CodeBatch {\n    id\n    name\n    prefix\n    itemId\n    itemName\n    badgeIds\n    paintIds\n    eventIds\n    codeCount\n    usesPerCode\n    redemptions\n    expiresAt\n    disabledAt\n    createdBy {\n      id\n      displayName\n    }\n    createdAt\n    custom\n    customCode\n    codeLength\n    maxUses\n    perAccountLimit\n    startsAt\n    note\n    subscriptionDays\n    skipCheckout\n    autoRenew\n    pending\n    disabledCodes\n    status\n  }\n": typeof types.CodeBatchFieldsFragmentDoc,
    "\n  query CodeBatches($page: Int, $perPage: Int) {\n    codeBatches(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...CodeBatchFields\n      }\n    }\n  }\n": typeof types.CodeBatchesDocument,
    "\n  mutation CreateCodeBatch($input: CodeBatchInput!) {\n    createCodeBatch(input: $input) {\n      batch {\n        ...CodeBatchFields\n      }\n      codes\n      revealable\n    }\n  }\n": typeof types.CreateCodeBatchDocument,
    "\n  mutation DisableCodeBatch($id: String!) {\n    disableCodeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n": typeof types.DisableCodeBatchDocument,
    "\n  mutation DeleteCodeBatch($id: String!) {\n    deleteCodeBatch(id: $id)\n  }\n": typeof types.DeleteCodeBatchDocument,
    "\n  mutation EnableCodeBatch($id: String!) {\n    enableCodeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n": typeof types.EnableCodeBatchDocument,
    "\n  query CodeBatch($id: String!) {\n    codeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n": typeof types.CodeBatchDocument,
    "\n  query RedeemCodes($batchId: String!, $page: Int, $perPage: Int) {\n    redeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        hint\n        uses\n        pending\n        disabledAt\n        createdAt\n        revealable\n      }\n    }\n  }\n": typeof types.RedeemCodesDocument,
    "\n  mutation RevealRedeemCodes($batchId: String!, $page: Int, $perPage: Int) {\n    revealRedeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        hint\n        code\n      }\n    }\n  }\n": typeof types.RevealRedeemCodesDocument,
    "\n  mutation SetRedeemCodeDisabled($id: String!, $disabled: Boolean!) {\n    setRedeemCodeDisabled(id: $id, disabled: $disabled) {\n      id\n      hint\n      uses\n      pending\n      disabledAt\n      createdAt\n      revealable\n    }\n  }\n": typeof types.SetRedeemCodeDisabledDocument,
    "\n  query CodeRedemptions($batchId: String!, $page: Int, $perPage: Int) {\n    codeRedemptions(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        codeId\n        codeHint\n        account {\n          id\n          displayName\n          avatar\n        }\n        status\n        redeemedAt\n        completedAt\n        heldUntil\n      }\n    }\n  }\n": typeof types.CodeRedemptionsDocument,
    "\n  query ShopCounts($items: Boolean!, $orders: Boolean!, $codes: Boolean!) {\n    shopItems(all: true) @include(if: $items) {\n      id\n    }\n    orders(page: 1, perPage: 1) @include(if: $orders) {\n      total\n    }\n    codeBatches(page: 1, perPage: 1) @include(if: $codes) {\n      total\n    }\n  }\n": typeof types.ShopCountsDocument,
    "\n  fragment SubscriptionFields on SubscriptionBilling {\n    available\n    state\n    paidUntil\n    renewsAt\n    canManage\n    trial\n  }\n": typeof types.SubscriptionFieldsFragmentDoc,
    "\n  mutation SubscriptionPortal {\n    subscriptionPortal\n  }\n": typeof types.SubscriptionPortalDocument,
    "\n  query AccountSubscriptionBilling($accountId: String!) {\n    accountSubscriptionBilling(accountId: $accountId) {\n      ...SubscriptionFields\n    }\n  }\n": typeof types.AccountSubscriptionBillingDocument,
    "\n  fragment AnnouncementFields on Announcement {\n    id\n    kind\n    text\n    linkUrl\n    linkLabel\n    badgeId\n    types\n    title\n    details\n    startsAt\n    endsAt\n    endedAt\n    createdAt\n    updatedAt\n    live\n    emote {\n      id\n      name\n      host\n      animated\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n  }\n": typeof types.AnnouncementFieldsFragmentDoc,
    "\n  query ActiveAnnouncement {\n    activeAnnouncement {\n      ...AnnouncementFields\n    }\n  }\n": typeof types.ActiveAnnouncementDocument,
    "\n  query ActivePopups {\n    activePopups {\n      ...AnnouncementFields\n    }\n  }\n": typeof types.ActivePopupsDocument,
    "\n  query Announcements {\n    announcements {\n      ...AnnouncementFields\n    }\n  }\n": typeof types.AnnouncementsDocument,
    "\n  mutation CreateAnnouncement($input: AnnouncementInput!) {\n    createAnnouncement(input: $input) {\n      ...AnnouncementFields\n    }\n  }\n": typeof types.CreateAnnouncementDocument,
    "\n  mutation UpdateAnnouncement($id: String!, $input: AnnouncementInput!) {\n    updateAnnouncement(id: $id, input: $input) {\n      ...AnnouncementFields\n    }\n  }\n": typeof types.UpdateAnnouncementDocument,
    "\n  mutation EndAnnouncement($id: String!) {\n    endAnnouncement(id: $id) {\n      ...AnnouncementFields\n    }\n  }\n": typeof types.EndAnnouncementDocument,
    "\n  query NotificationPrefs {\n    myNotificationPrefs {\n      kind\n      notify\n      toast\n      required\n    }\n  }\n": typeof types.NotificationPrefsDocument,
    "\n  mutation SetNotificationPrefs($prefs: [NotificationPrefInput!]!) {\n    setNotificationPrefs(prefs: $prefs) {\n      kind\n      notify\n      toast\n      required\n    }\n  }\n": typeof types.SetNotificationPrefsDocument,
    "\n  query SignInPlatforms {\n    signInPlatforms\n  }\n": typeof types.SignInPlatformsDocument,
    "\n  fragment SentMessageFields on SentStaffMessage {\n    id\n    tone\n    types\n    title\n    text\n    showSender\n    sentBy {\n      id\n      displayName\n      avatar\n    }\n    createdAt\n    withdrawnAt\n    recipientCount\n    seenCount\n  }\n": typeof types.SentMessageFieldsFragmentDoc,
    "\n  query StaffMessages($before: String, $accountId: String) {\n    staffMessages(before: $before, accountId: $accountId) {\n      ...SentMessageFields\n    }\n  }\n": typeof types.StaffMessagesDocument,
    "\n  query StaffMessageRecipients($id: String!) {\n    staffMessageRecipients(id: $id) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      seenAt\n    }\n  }\n": typeof types.StaffMessageRecipientsDocument,
    "\n  mutation SendStaffMessage($input: StaffMessageInput!) {\n    sendStaffMessage(input: $input) {\n      ...SentMessageFields\n    }\n  }\n": typeof types.SendStaffMessageDocument,
    "\n  mutation WithdrawStaffMessage($id: String!) {\n    withdrawStaffMessage(id: $id)\n  }\n": typeof types.WithdrawStaffMessageDocument,
    "\n  query MyStaffMessages {\n    myStaffMessages {\n      id\n      tone\n      title\n      text\n      senderName\n      open\n      createdAt\n    }\n  }\n": typeof types.MyStaffMessagesDocument,
    "\n  mutation CloseStaffMessage($id: String!, $place: AnnouncementType!) {\n    closeStaffMessage(id: $id, place: $place)\n  }\n": typeof types.CloseStaffMessageDocument,
    "\n  query PublicRestriction($accountId: String!) {\n    publicRestriction(accountId: $accountId) {\n      wholeAccount\n      temporary\n    }\n  }\n": typeof types.PublicRestrictionDocument,
    "\n  query MyRestrictions {\n    myRestrictions {\n      kind\n      endsAt\n    }\n  }\n": typeof types.MyRestrictionsDocument,
    "\n  query StaffNotes($accountId: String!) {\n    staffNotes(accountId: $accountId) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": typeof types.StaffNotesDocument,
    "\n  mutation AddStaffNote($accountId: String!, $body: String!) {\n    addStaffNote(accountId: $accountId, body: $body) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": typeof types.AddStaffNoteDocument,
    "\n  mutation DeleteStaffNote($id: String!) {\n    deleteStaffNote(id: $id)\n  }\n": typeof types.DeleteStaffNoteDocument,
    "\n  query AccountSessions($accountId: String!) {\n    accountSessions(accountId: $accountId) {\n      id\n      kind\n      device\n      createdAt\n      lastSeenAt\n      expiresAt\n    }\n  }\n": typeof types.AccountSessionsDocument,
    "\n  fragment SubscriptionPaymentFields on SubscriptionPayment {\n    provider\n    polarOrderId\n    polarSubscriptionId\n    amountCents\n    currency\n    billingReason\n    granted\n    status\n    paidAt\n    refundRequestedAt\n    refundedAt\n  }\n": typeof types.SubscriptionPaymentFieldsFragmentDoc,
    "\n  query AccountSubscriptionPayments($accountId: String!) {\n    accountSubscriptionPayments(accountId: $accountId) {\n      ...SubscriptionPaymentFields\n    }\n  }\n": typeof types.AccountSubscriptionPaymentsDocument,
    "\n  mutation RefundSubscriptionPayment($polarOrderId: String!, $reason: String!) {\n    refundSubscriptionPayment(polarOrderId: $polarOrderId, reason: $reason) {\n      ...SubscriptionPaymentFields\n    }\n  }\n": typeof types.RefundSubscriptionPaymentDocument,
    "\n  mutation GrantSubscription($accountId: String!, $days: Int!, $reason: String!) {\n    grantSubscription(accountId: $accountId, days: $days, reason: $reason) {\n      id\n      plan\n      state\n      startsAt\n      endsAt\n      source\n    }\n  }\n": typeof types.GrantSubscriptionDocument,
    "\n  fragment StaffGiftFields on StaffGift {\n    id\n    provider\n    kind\n    anonymous\n    status\n    amountCents\n    currency\n    polarOrderId\n    checkoutId\n    createdAt\n    paidAt\n    refundRequestedAt\n    refundedAt\n    buyer {\n      ...GiftPartyFields\n    }\n    recipient {\n      ...GiftPartyFields\n    }\n  }\n": typeof types.StaffGiftFieldsFragmentDoc,
    "\n  query AccountSubscriptionGifts($accountId: String!) {\n    accountSubscriptionGifts(accountId: $accountId) {\n      ...StaffGiftFields\n    }\n  }\n": typeof types.AccountSubscriptionGiftsDocument,
    "\n  mutation RefundSubscriptionGift($giftId: String!, $reason: String!) {\n    refundSubscriptionGift(giftId: $giftId, reason: $reason) {\n      ...StaffGiftFields\n    }\n  }\n": typeof types.RefundSubscriptionGiftDocument,
    "\n  query AccountSubscriptions($accountId: String!) {\n    accountSubscriptions(accountId: $accountId) {\n      id\n      plan\n      state\n      startsAt\n      endsAt\n      source\n    }\n  }\n": typeof types.AccountSubscriptionsDocument,
    "\n  fragment GrantFields on EntitlementGrant {\n    kind\n    itemId\n    itemName\n    accountId\n    source\n    reason\n    grantedBy\n    grantedAt\n    orderId\n    orderName\n    orderStatus\n    codeBatchId\n    codeBatchName\n    rewardId\n    rewardMonths\n    months\n    revokedAt\n    revokedBy\n    revokeReason\n    active\n  }\n": typeof types.GrantFieldsFragmentDoc,
    "\n  query EntitlementGraph($accountId: String!) {\n    entitlementGraph(accountId: $accountId) {\n      ...GrantFields\n    }\n  }\n": typeof types.EntitlementGraphDocument,
    "\n  query EntitlementHolders($kind: GrantKind!, $id: String!) {\n    entitlementHolders(kind: $kind, id: $id) {\n      ...GrantFields\n    }\n  }\n": typeof types.EntitlementHoldersDocument,
    "\n  query StandingSettings {\n    standingSettings {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n    standingSettingsDefaults {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n    }\n  }\n": typeof types.StandingSettingsDocument,
    "\n  query StandingRules {\n    standingSettings {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n    }\n  }\n": typeof types.StandingRulesDocument,
    "\n  mutation SetStandingSettings($input: StandingSettingsInput!) {\n    setStandingSettings(input: $input) {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n  }\n": typeof types.SetStandingSettingsDocument,
    "\n  fragment StatDayFields on StatDay {\n    day\n    accountsNew\n    accountsTotal\n    linksTwitch\n    linksKick\n    linksDiscord\n    identitiesTwitch\n    identitiesKick\n    identitiesDiscord\n    activeAccounts\n    visitors\n    emotesUploaded\n    emotesImported\n    emotesApproved\n    emotesRejected\n    emotesLive\n    setAdds\n    setRemoves\n    slotsTotal\n    channelAdds\n    channelRemoves\n    channelsNew\n    channelsTotal\n    setsNew\n    setsTotal\n    reportsNew\n  }\n": typeof types.StatDayFieldsFragmentDoc,
    "\n  query SiteStats($days: Int) {\n    siteStats(days: $days) {\n      rangeDays\n      from\n      to\n      updatedAt\n      activeSince\n      visitorsSince\n      days {\n        ...StatDayFields\n      }\n      previousDays {\n        ...StatDayFields\n      }\n      topEmotes {\n        channels\n        sets\n        emote {\n          id\n          name\n          host\n          animated\n          files {\n            name\n            format\n            scale\n            width\n            height\n            size\n            isStatic\n          }\n        }\n      }\n      mostAdded {\n        channelsAdded\n        channelsRemoved\n        emote {\n          id\n          name\n          host\n          animated\n          files {\n            name\n            format\n            scale\n            width\n            height\n            size\n            isStatic\n          }\n        }\n      }\n    }\n  }\n": typeof types.SiteStatsDocument,
    "\n  query SiteMoneyStats($days: Int) {\n    siteMoneyStats(days: $days) {\n      rangeDays\n      from\n      to\n      days {\n        day\n        orders\n        subscriptionPayments\n        subscribers\n        subsNew\n        subsRenewed\n        subsEnded\n        trialsStarted\n        trialsConverted\n        gifts\n        revenue {\n          currency\n          cents\n        }\n      }\n      previousDays {\n        day\n        orders\n        subscriptionPayments\n        subscribers\n        subsNew\n        subsRenewed\n        subsEnded\n        trialsStarted\n        trialsConverted\n        gifts\n        revenue {\n          currency\n          cents\n        }\n      }\n    }\n  }\n": typeof types.SiteMoneyStatsDocument,
    "\n  fragment InsightDayFields on InsightDay {\n    day\n    cohortSize\n    cohortLinked\n    cohortEmoted\n    cohortBack7\n    cohortBack30\n    queuePending\n    reviewMedianMinutes\n    reviewP90Minutes\n    uploadsFailed\n    apiKeys\n    apiKeysUsed\n    appSignIns\n    webhookDeliveries\n    webhookFailures\n    rateLimited\n    wsPeak\n    wsAverage\n    requests\n    serverErrors\n    latencyP95Ms\n    searches\n    searchesEmpty\n    channelsTwitch\n    channelsKick\n    activeChannelsTwitch\n    activeChannelsKick\n    channelsNewTwitch\n    channelsNewKick\n  }\n": typeof types.InsightDayFieldsFragmentDoc,
    "\n  query SiteInsights($days: Int) {\n    siteInsights(days: $days) {\n      rangeDays\n      from\n      to\n      since\n      returnsSince\n      days {\n        ...InsightDayFields\n      }\n      previousDays {\n        ...InsightDayFields\n      }\n      zeroSearches {\n        query\n        count\n      }\n      badges {\n        id\n        name\n        shown\n        owned\n      }\n      paints {\n        id\n        name\n        shown\n        owned\n      }\n    }\n  }\n": typeof types.SiteInsightsDocument,
    "\n  fragment SubscriberRewardFields on SubscriberReward {\n    id\n    minMonths\n    note\n    state\n    launchAt\n    launchedAt\n    endsAt\n    holders\n    waiting\n    createdAt\n    updatedAt\n    items {\n      kind\n      id\n      name\n      hiddenInHub\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n    }\n  }\n": typeof types.SubscriberRewardFieldsFragmentDoc,
    "\n  fragment SubscriberRewardRunFields on SubscriberRewardRun {\n    id\n    trigger\n    state\n    rewardId\n    requestedBy {\n      id\n      displayName\n    }\n    launched\n    given\n    accounts\n    error\n    createdAt\n    startedAt\n    finishedAt\n  }\n": typeof types.SubscriberRewardRunFieldsFragmentDoc,
    "\n  query SubscriberRewards {\n    subscriberRewards {\n      rewards {\n        ...SubscriberRewardFields\n      }\n      subscribers\n      waiting\n      nextRunAt\n      openRun {\n        ...SubscriberRewardRunFields\n      }\n      runs {\n        ...SubscriberRewardRunFields\n      }\n    }\n  }\n": typeof types.SubscriberRewardsDocument,
    "\n  query SubscriberRewardPreview($minMonths: Int!, $items: [SubscriberRewardItemInput!]!) {\n    subscriberRewardPreview(minMonths: $minMonths, items: $items) {\n      accounts\n      cosmetics\n    }\n  }\n": typeof types.SubscriberRewardPreviewDocument,
    "\n  query MySubscriberProgress {\n    mySubscriberProgress {\n      subscribed\n      months\n      steps\n      nextStep\n    }\n  }\n": typeof types.MySubscriberProgressDocument,
    "\n  mutation CreateSubscriberReward($input: SubscriberRewardInput!) {\n    createSubscriberReward(input: $input) {\n      ...SubscriberRewardFields\n    }\n  }\n": typeof types.CreateSubscriberRewardDocument,
    "\n  mutation UpdateSubscriberReward($id: String!, $input: SubscriberRewardInput!) {\n    updateSubscriberReward(id: $id, input: $input) {\n      ...SubscriberRewardFields\n    }\n  }\n": typeof types.UpdateSubscriberRewardDocument,
    "\n  mutation DeleteSubscriberReward($id: String!) {\n    deleteSubscriberReward(id: $id)\n  }\n": typeof types.DeleteSubscriberRewardDocument,
    "\n  mutation EndSubscriberReward($id: String!) {\n    endSubscriberReward(id: $id) {\n      ...SubscriberRewardFields\n    }\n  }\n": typeof types.EndSubscriberRewardDocument,
    "\n  mutation SetSubscriberRewardItemHidden($rewardId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $hidden: Boolean!) {\n    setSubscriberRewardItemHidden(rewardId: $rewardId, kind: $kind, cosmeticId: $cosmeticId, hidden: $hidden) {\n      ...SubscriberRewardFields\n    }\n  }\n": typeof types.SetSubscriberRewardItemHiddenDocument,
    "\n  mutation PushSubscriberReward($id: String!) {\n    pushSubscriberReward(id: $id) {\n      ...SubscriberRewardRunFields\n    }\n  }\n": typeof types.PushSubscriberRewardDocument,
    "\n  mutation RunSubscriberRewards {\n    runSubscriberRewards {\n      ...SubscriberRewardRunFields\n    }\n  }\n": typeof types.RunSubscriberRewardsDocument,
    "\n  fragment HubBillingFields on SubscriptionBilling {\n    available\n    state\n    plan\n    nextPlan\n    nextPlanAt\n    paidUntil\n    renewsAt\n    chargeMovedFrom\n    chargeMovingTo\n    nextChargeCents\n    nextChargeCurrency\n    canManage\n    canMove\n    moved\n    trial\n    offers {\n      plan\n      priceCents\n      currency\n    }\n    giftOffers {\n      kind\n      months\n      days\n      priceCents\n      currency\n    }\n  }\n": typeof types.HubBillingFieldsFragmentDoc,
    "\n  fragment GiftPartyFields on GiftParty {\n    id\n    displayName\n    login\n    platform\n    avatar\n  }\n": typeof types.GiftPartyFieldsFragmentDoc,
    "\n  query MySubscription {\n    mySubscription {\n      ...HubBillingFields\n    }\n  }\n": typeof types.MySubscriptionDocument,
    "\n  mutation StartSubscriptionCheckout($plan: SubscriptionPlan!) {\n    startSubscriptionCheckout(plan: $plan) {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n": typeof types.StartSubscriptionCheckoutDocument,
    "\n  mutation MoveSubscription {\n    moveSubscription {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n": typeof types.MoveSubscriptionDocument,
    "\n  mutation CancelSubscription {\n    cancelSubscription {\n      ...HubBillingFields\n    }\n  }\n": typeof types.CancelSubscriptionDocument,
    "\n  mutation ResumeSubscription {\n    resumeSubscription {\n      ...HubBillingFields\n    }\n  }\n": typeof types.ResumeSubscriptionDocument,
    "\n  mutation ChangeSubscriptionPlan($plan: SubscriptionPlan!) {\n    changeSubscriptionPlan(plan: $plan) {\n      ...HubBillingFields\n    }\n  }\n": typeof types.ChangeSubscriptionPlanDocument,
    "\n  mutation KeepSubscriptionPlan {\n    keepSubscriptionPlan {\n      ...HubBillingFields\n    }\n  }\n": typeof types.KeepSubscriptionPlanDocument,
    "\n  fragment HubCosmeticFields on SubscriberRewardItem {\n    kind\n    id\n    name\n    badge {\n      ...BadgeFields\n    }\n    paint {\n      ...PaintFields\n    }\n  }\n": typeof types.HubCosmeticFieldsFragmentDoc,
    "\n  query HubProgress {\n    mySubscriberProgress {\n      subscribed\n      months\n      steps\n      nextStep\n      totalDays\n      currentCosmetics {\n        ...HubCosmeticFields\n      }\n      reachedStep\n      reachedCosmetics {\n        ...HubCosmeticFields\n      }\n      nextCosmetics {\n        ...HubCosmeticFields\n      }\n      nextStepAt\n      reachedPending\n      nextRunAt\n      changesInSeconds\n    }\n  }\n": typeof types.HubProgressDocument,
    "\n  query MyReceivedGifts($limit: Int) {\n    myReceivedGifts(limit: $limit) {\n      id\n      kind\n      anonymous\n      startsAt\n      endsAt\n      state\n      from {\n        ...GiftPartyFields\n      }\n    }\n  }\n": typeof types.MyReceivedGiftsDocument,
    "\n  query MySentGifts($limit: Int) {\n    mySentGifts(limit: $limit) {\n      id\n      kind\n      anonymous\n      status\n      createdAt\n      paidAt\n      checkoutId\n      recipient {\n        ...GiftPartyFields\n      }\n    }\n  }\n": typeof types.MySentGiftsDocument,
    "\n  mutation StartGiftCheckout($recipientId: String!, $kind: GiftKind!, $anonymous: Boolean!, $recipientPlatform: Platform, $recipientLogin: String) {\n    startGiftCheckout(recipientId: $recipientId, kind: $kind, anonymous: $anonymous, recipientPlatform: $recipientPlatform, recipientLogin: $recipientLogin) {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n": typeof types.StartGiftCheckoutDocument,
    "\n  fragment PersonCountFields on PersonCount {\n    account {\n      id\n      displayName\n      avatar\n    }\n    identities {\n      platform\n      login\n      displayName\n    }\n    count\n  }\n": typeof types.PersonCountFieldsFragmentDoc,
    "\n  query ActivityTopActors($accountId: String, $emoteId: String, $filter: ActivityFilter, $limit: Int) {\n    activityTopActors(accountId: $accountId, emoteId: $emoteId, filter: $filter, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": typeof types.ActivityTopActorsDocument,
    "\n  query AuditTopPeople(\n    $by: AuditPersonRole\n    $targetKind: String\n    $targetId: String\n    $actorId: String\n    $action: String\n    $actions: [String!]\n    $since: String\n    $until: String\n    $limit: Int\n  ) {\n    auditTopPeople(\n      by: $by\n      targetKind: $targetKind\n      targetId: $targetId\n      actorId: $actorId\n      action: $action\n      actions: $actions\n      since: $since\n      until: $until\n      limit: $limit\n    ) {\n      ...PersonCountFields\n    }\n  }\n": typeof types.AuditTopPeopleDocument,
    "\n  query OrderTopBuyers($status: OrderStatus, $itemId: String, $limit: Int) {\n    orderTopBuyers(status: $status, itemId: $itemId, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": typeof types.OrderTopBuyersDocument,
    "\n  query ReviewTopUploaders($filter: ReviewQueueFilter, $limit: Int) {\n    reviewTopUploaders(filter: $filter, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": typeof types.ReviewTopUploadersDocument,
    "\n  query EntitlementTopHolders($limit: Int) {\n    entitlementTopHolders(limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": typeof types.EntitlementTopHoldersDocument,
};
const documents: Documents = {
    "\n  fragment StudioPaintFields on Paint {\n    id\n    name\n    kind\n    angle\n    repeat\n    shape\n    color\n    stops {\n      at\n      color\n    }\n    shadows {\n      x\n      y\n      radius\n      color\n    }\n    image {\n      id\n      host\n      ready\n      width\n      height\n      animated\n      files {\n        name\n        format\n        scale\n        width\n        height\n        isStatic\n      }\n    }\n    updatedAt\n  }\n": types.StudioPaintFieldsFragmentDoc,
    "\n  query StudioPaints {\n    cosmetics {\n      paints {\n        ...StudioPaintFields\n      }\n    }\n  }\n": types.StudioPaintsDocument,
    "\n  mutation StudioCreatePaint($input: PaintInput!) {\n    createPaint(input: $input) {\n      ...StudioPaintFields\n    }\n  }\n": types.StudioCreatePaintDocument,
    "\n  mutation StudioUpdatePaint($id: String!, $input: PaintInput!) {\n    updatePaint(id: $id, input: $input) {\n      ...StudioPaintFields\n    }\n  }\n": types.StudioUpdatePaintDocument,
    "\n  query StudioCosmeticImage($id: String!) {\n    cosmeticImage(id: $id) {\n      id\n      host\n      ready\n      width\n      height\n      animated\n      files {\n        name\n        format\n        scale\n        width\n        height\n        isStatic\n      }\n    }\n  }\n": types.StudioCosmeticImageDocument,
    "\n  query StudioHistory {\n    paintStudioHistory\n  }\n": types.StudioHistoryDocument,
    "\n  mutation StudioSaveHistory($history: String!) {\n    savePaintStudioHistory(history: $history)\n  }\n": types.StudioSaveHistoryDocument,
    "\n  mutation SetDisplayPlatform($platform: Platform!) {\n    setDisplayPlatform(platform: $platform) {\n      id\n      displayPlatform\n    }\n  }\n": types.SetDisplayPlatformDocument,
    "\n  mutation SignOutEverywhere {\n    signOutEverywhere\n  }\n": types.SignOutEverywhereDocument,
    "\n  mutation Unlink($platform: Platform!) {\n    unlinkIdentity(platform: $platform) {\n      id\n    }\n  }\n": types.UnlinkDocument,
    "\n  query MyNotifications {\n    myNotifications {\n      id\n      kind\n      payload\n      createdAt\n      read\n    }\n  }\n": types.MyNotificationsDocument,
    "\n  query NoteEmotes($ids: [ID!]!) {\n    emotes(ids: $ids) {\n      id\n      host\n      animated\n      processing\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n  }\n": types.NoteEmotesDocument,
    "\n  mutation MarkRead($ids: [String!]) {\n    markNotificationsRead(ids: $ids)\n  }\n": types.MarkReadDocument,
    "\n  query UnreadCount {\n    unreadNotificationCount\n  }\n": types.UnreadCountDocument,
    "\n  query MySessions {\n    mySessions {\n      id\n      kind\n      device\n      createdAt\n      lastSeenAt\n      expiresAt\n      current\n    }\n  }\n": types.MySessionsDocument,
    "\n  query MyConsoleToken {\n    myConsoleToken {\n      id\n      createdAt\n      expiresAt\n    }\n  }\n": types.MyConsoleTokenDocument,
    "\n  mutation RevokeSession($id: String!) {\n    revokeSession(id: $id)\n  }\n": types.RevokeSessionDocument,
    "\n  mutation RevokeOtherSessions {\n    revokeOtherSessions\n  }\n": types.RevokeOtherSessionsDocument,
    "\n  mutation ExportMyData {\n    exportMyData\n  }\n": types.ExportMyDataDocument,
    "\n  mutation DeleteAccount($confirm: String!) {\n    deleteAccount(confirm: $confirm)\n  }\n": types.DeleteAccountDocument,
    "\n  query PendingDeletion {\n    pendingDeletion {\n      requestedAt\n      eraseAfter\n      displayName\n      avatar\n    }\n  }\n": types.PendingDeletionDocument,
    "\n  mutation RestoreAccount {\n    restoreAccount\n  }\n": types.RestoreAccountDocument,
    "\n  query MyRoles {\n    me {\n      id\n      roles {\n        id\n        name\n        public\n        invisible\n        color\n      }\n    }\n  }\n": types.MyRolesDocument,
    "\n  query Me {\n    me {\n      id\n      createdAt\n      permissions\n      displayPlatform\n      importPromptSeen\n      subscribed\n      bugReportsBlocked\n      avatar\n      setSlots {\n        unlocked\n        max\n        step\n        next\n        nextAt\n      }\n      identities {\n        platform\n        platformUserId\n        login\n        displayName\n        avatar\n      }\n    }\n  }\n": types.MeDocument,
    "\n  query AccountActivity($accountId: String!, $before: String, $limit: Int, $filter: ActivityFilter) {\n    accountActivityPage(accountId: $accountId, before: $before, limit: $limit, filter: $filter) {\n      entries {\n        id\n        kind\n        actor {\n          id\n          displayName\n          avatar\n        }\n        editor {\n          id\n          displayName\n          avatar\n        }\n        set {\n          id\n          name\n        }\n        emote {\n          id\n          name\n          host\n          files {\n            name\n            width\n            height\n            isStatic\n          }\n        }\n        fromName\n        toName\n        badge {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        paint {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        font {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        createdAt\n      }\n      next\n    }\n  }\n": types.AccountActivityDocument,
    "\n  query EmoteActivity($emoteId: String!, $before: String, $limit: Int, $actorId: String) {\n    emoteActivityPage(emoteId: $emoteId, before: $before, limit: $limit, actorId: $actorId) {\n      entries {\n        id\n        kind\n        actor {\n          id\n          displayName\n          avatar\n        }\n        set {\n          id\n          name\n        }\n        emote {\n          id\n          name\n          host\n          files {\n            name\n            width\n            height\n            isStatic\n          }\n        }\n        fromName\n        toName\n        badge {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        paint {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        createdAt\n      }\n      next\n    }\n  }\n": types.EmoteActivityDocument,
    "\n  fragment AdminEventRow on EmoteEvent {\n    id\n    slug\n    title\n    description\n    state\n    claimFrom\n    claimUntil\n    claimRoleId\n    claimRoleName\n    claimOpen\n    holderCount\n    createdAt\n    updatedAt\n    set {\n      id\n      name\n      capacity\n      slotsUsed\n    }\n    banner {\n      ...CosmeticImageFields\n    }\n    badges {\n      id\n      name\n    }\n    paints {\n      id\n      name\n    }\n  }\n": types.AdminEventRowFragmentDoc,
    "\n  fragment AdminEventFields on EmoteEvent {\n    ...AdminEventRow\n    set {\n      emotes {\n        name\n        emote {\n          id\n          name\n        }\n      }\n    }\n  }\n": types.AdminEventFieldsFragmentDoc,
    "\n  query AdminEvents($state: EventState) {\n    events(state: $state) {\n      ...AdminEventRow\n    }\n  }\n": types.AdminEventsDocument,
    "\n  query AdminEvent($slug: String!) {\n    event(slug: $slug) {\n      ...AdminEventFields\n    }\n  }\n": types.AdminEventDocument,
    "\n  mutation CreateEvent($input: CreateEvent!) {\n    createEvent(input: $input) {\n      ...AdminEventFields\n    }\n  }\n": types.CreateEventDocument,
    "\n  mutation UpdateEvent($id: String!, $input: UpdateEvent!) {\n    updateEvent(id: $id, input: $input) {\n      ...AdminEventFields\n    }\n  }\n": types.UpdateEventDocument,
    "\n  mutation DeleteEvent($id: String!) {\n    deleteEvent(id: $id)\n  }\n": types.DeleteEventDocument,
    "\n  mutation GrantEventSet($eventId: String!, $accountId: String!, $reason: String) {\n    grantEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)\n  }\n": types.GrantEventSetDocument,
    "\n  mutation GrantEventSetList($eventId: String!, $input: EventListGrant!) {\n    grantEventSetList(eventId: $eventId, input: $input) {\n      granted\n      already\n      notFound\n      refused\n    }\n  }\n": types.GrantEventSetListDocument,
    "\n  mutation RevokeEventSet($eventId: String!, $accountId: String!, $reason: String) {\n    revokeEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)\n  }\n": types.RevokeEventSetDocument,
    "\n  mutation RevokeEventEverything($eventId: String!, $accountId: String!, $reason: String) {\n    revokeEventEverything(eventId: $eventId, accountId: $accountId, reason: $reason) {\n      set\n      badgeIds\n      paintIds\n    }\n  }\n": types.RevokeEventEverythingDocument,
    "\n  query EventHolders($eventId: String!, $search: String, $page: Int, $perPage: Int) {\n    eventHolders(eventId: $eventId, search: $search, page: $page, perPage: $perPage) {\n      total\n      items {\n        account {\n          id\n          displayName\n        }\n        source\n        reason\n        grantedBy {\n          id\n          displayName\n        }\n        grantedAt\n        badgeIds\n        paintIds\n      }\n    }\n  }\n": types.EventHoldersDocument,
    "\n  fragment EventGiftGoalFields on EventGiftGoal {\n    id\n    eventId\n    giftsNeeded\n    countsFrom\n    countsUntil\n    note\n    reached\n    createdAt\n    updatedAt\n    items {\n      kind\n      id\n      name\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n    }\n  }\n": types.EventGiftGoalFieldsFragmentDoc,
    "\n  query EventGiftGoals($eventId: String!) {\n    eventGiftGoals(eventId: $eventId) {\n      ...EventGiftGoalFields\n    }\n  }\n": types.EventGiftGoalsDocument,
    "\n  mutation CreateEventGiftGoal($eventId: String!, $input: EventGiftGoalInput!) {\n    createEventGiftGoal(eventId: $eventId, input: $input) {\n      ...EventGiftGoalFields\n    }\n  }\n": types.CreateEventGiftGoalDocument,
    "\n  mutation UpdateEventGiftGoal($id: String!, $input: EventGiftGoalInput!) {\n    updateEventGiftGoal(id: $id, input: $input) {\n      ...EventGiftGoalFields\n    }\n  }\n": types.UpdateEventGiftGoalDocument,
    "\n  mutation DeleteEventGiftGoal($id: String!) {\n    deleteEventGiftGoal(id: $id)\n  }\n": types.DeleteEventGiftGoalDocument,
    "\n  query User($platform: Platform!, $login: String!) {\n    channelByLogin(platform: $platform, login: $login) {\n      platform\n      platformChannelId\n      login\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.UserDocument,
    "\n  query UserDetails($accountId: String!, $status: Boolean!, $roles: Boolean!) {\n    accountStatus(accountId: $accountId) @include(if: $status) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n    accountRoles(accountId: $accountId) @include(if: $roles) {\n      ...RoleFields\n    }\n  }\n": types.UserDetailsDocument,
    "\n  query AccountPermissions($accountId: String!) {\n    accountPermissions(accountId: $accountId) {\n      permission\n      granted\n      effect\n      roleId\n      roleName\n      owner\n    }\n  }\n": types.AccountPermissionsDocument,
    "\n  query AllRoles {\n    roles {\n      ...RoleFields\n    }\n  }\n": types.AllRolesDocument,
    "\n  mutation PlaceRestriction($accountId: String!, $input: RestrictionInput!) {\n    placeRestriction(accountId: $accountId, input: $input) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n  }\n": types.PlaceRestrictionDocument,
    "\n  mutation LiftRestriction($accountId: String!, $kind: RestrictionKind!, $reason: String) {\n    liftRestriction(accountId: $accountId, kind: $kind, reason: $reason) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n  }\n": types.LiftRestrictionDocument,
    "\n  query AccountRestrictions($accountId: String!) {\n    accountRestrictions(accountId: $accountId) {\n      id\n      kind\n      reason\n      endsAt\n      createdBy\n      createdAt\n      liftedAt\n      liftedBy\n      active\n    }\n  }\n": types.AccountRestrictionsDocument,
    "\n  mutation AssignRole($accountId: String!, $roleId: String!) {\n    assignRole(accountId: $accountId, roleId: $roleId)\n  }\n": types.AssignRoleDocument,
    "\n  mutation UnassignRole($accountId: String!, $roleId: String!) {\n    unassignRole(accountId: $accountId, roleId: $roleId)\n  }\n": types.UnassignRoleDocument,
    "\n  mutation StartAvifBackfill {\n    startAvifBackfill\n  }\n": types.StartAvifBackfillDocument,
    "\n  query Audit(\n    $targetKind: String\n    $targetId: String\n    $actorId: String\n    $action: String\n    $actions: [String!]\n    $since: String\n    $until: String\n    $before: String\n    $limit: Int\n  ) {\n    auditLog(\n      targetKind: $targetKind\n      targetId: $targetId\n      actorId: $actorId\n      action: $action\n      actions: $actions\n      since: $since\n      until: $until\n      before: $before\n      limit: $limit\n    ) {\n      id\n      actorId\n      action\n      targetKind\n      targetId\n      before\n      after\n      createdAt\n    }\n  }\n": types.AuditDocument,
    "\n  fragment AvatarFiles on CustomAvatar {\n    animated\n    animatedPreferred\n    staticUrl\n    animatedUrl\n    sizes {\n      size\n      staticUrl\n      animatedUrl\n    }\n  }\n": types.AvatarFilesFragmentDoc,
    "\n  fragment AvatarPictureFields on AvatarPicture {\n    id\n    state\n    error\n    animated\n    width\n    height\n    createdAt\n    files {\n      ...AvatarFiles\n    }\n  }\n": types.AvatarPictureFieldsFragmentDoc,
    "\n  fragment MyAvatarsFields on MyAvatars {\n    subscribed\n    currentId\n    animated\n    fallbackPlatform\n    fallbackAvatar\n    blocked {\n      until\n    }\n    limits {\n      maxBytes\n      maxSide\n      maxFrames\n      maxDurationMs\n      history\n      uploadsPerHour\n    }\n    pictures {\n      ...AvatarPictureFields\n    }\n  }\n": types.MyAvatarsFieldsFragmentDoc,
    "\n  query MyAvatars {\n    myAvatars {\n      ...MyAvatarsFields\n    }\n  }\n": types.MyAvatarsDocument,
    "\n  mutation SetAvatar($id: String) {\n    setAvatar(id: $id) {\n      ...MyAvatarsFields\n    }\n  }\n": types.SetAvatarDocument,
    "\n  mutation SetAvatarAnimated($animated: Boolean!) {\n    setAvatarAnimated(animated: $animated) {\n      ...MyAvatarsFields\n    }\n  }\n": types.SetAvatarAnimatedDocument,
    "\n  mutation DeleteAvatar($id: String!) {\n    deleteAvatar(id: $id) {\n      ...MyAvatarsFields\n    }\n  }\n": types.DeleteAvatarDocument,
    "\n  fragment AdminAvatarFields on AdminAvatar {\n    shown\n    pictures\n    current {\n      ...AvatarPictureFields\n    }\n    restriction {\n      id\n      until\n      reason\n      createdAt\n      createdBy {\n        id\n        displayName\n      }\n    }\n  }\n": types.AdminAvatarFieldsFragmentDoc,
    "\n  query AccountAvatar($accountId: String!) {\n    accountAvatar(accountId: $accountId) {\n      ...AdminAvatarFields\n    }\n  }\n": types.AccountAvatarDocument,
    "\n  mutation RemoveAccountAvatar($accountId: String!, $reason: String!) {\n    removeAccountAvatar(accountId: $accountId, reason: $reason)\n  }\n": types.RemoveAccountAvatarDocument,
    "\n  mutation RestrictAvatarUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {\n    restrictAvatarUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {\n      ...AdminAvatarFields\n    }\n  }\n": types.RestrictAvatarUploadsDocument,
    "\n  mutation LiftAvatarRestriction($accountId: String!) {\n    liftAvatarRestriction(accountId: $accountId) {\n      ...AdminAvatarFields\n    }\n  }\n": types.LiftAvatarRestrictionDocument,
    "\n  query BlockedPictures {\n    blockedPictures {\n      total\n      items {\n        sha256\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n": types.BlockedPicturesDocument,
    "\n  mutation LiftPictureBlock($sha256: String!) {\n    liftPictureBlock(sha256: $sha256)\n  }\n": types.LiftPictureBlockDocument,
    "\n  fragment BugReportFields on BugReport {\n    id\n    summary\n    details\n    page\n    client\n    status\n    priority\n    reporter {\n      id\n      displayName\n      avatar\n    }\n    assignee {\n      id\n      displayName\n      avatar\n    }\n    createdAt\n    updatedAt\n    doneAt\n  }\n": types.BugReportFieldsFragmentDoc,
    "\n  mutation ReportBug($input: BugReportInput!) {\n    reportBug(input: $input) {\n      id\n    }\n  }\n": types.ReportBugDocument,
    "\n  query BugReports($page: Int!, $perPage: Int!, $filter: BugReportFilter) {\n    bugReports(page: $page, perPage: $perPage, filter: $filter) {\n      total\n      page\n      perPage\n      items {\n        ...BugReportFields\n      }\n    }\n  }\n": types.BugReportsDocument,
    "\n  query BugReport($id: String!) {\n    bugReport(id: $id) {\n      ...BugReportFields\n    }\n  }\n": types.BugReportDocument,
    "\n  query BugReportCounts {\n    bugReportCounts {\n      open\n      inProgress\n      done\n      closed\n      mine\n    }\n  }\n": types.BugReportCountsDocument,
    "\n  query BugAssignees {\n    bugAssignees {\n      id\n      displayName\n      avatar\n    }\n  }\n": types.BugAssigneesDocument,
    "\n  mutation UpdateBugReport($id: String!, $input: BugReportUpdate!) {\n    updateBugReport(id: $id, input: $input) {\n      ...BugReportFields\n    }\n  }\n": types.UpdateBugReportDocument,
    "\n  fragment CampaignFields on Campaign {\n    id\n    name\n    title\n    body\n    trigger\n    reward\n    trialDays\n    autoRenew\n    repeat\n    enabled\n    startsAt\n    endsAt\n    note\n    active\n    triggered\n    started\n    claimed\n    createdAt\n    updatedAt\n  }\n": types.CampaignFieldsFragmentDoc,
    "\n  query Campaigns {\n    campaigns {\n      ...CampaignFields\n    }\n  }\n": types.CampaignsDocument,
    "\n  mutation CreateCampaign($input: CampaignInput!) {\n    createCampaign(input: $input) {\n      ...CampaignFields\n    }\n  }\n": types.CreateCampaignDocument,
    "\n  mutation UpdateCampaign($id: String!, $input: CampaignInput!) {\n    updateCampaign(id: $id, input: $input) {\n      ...CampaignFields\n    }\n  }\n": types.UpdateCampaignDocument,
    "\n  mutation DeleteCampaign($id: String!) {\n    deleteCampaign(id: $id)\n  }\n": types.DeleteCampaignDocument,
    "\n  fragment CampaignOfferFields on CampaignOffer {\n    campaignId\n    title\n    body\n    trigger\n    reward\n    trialDays\n    autoRenew\n    endsAt\n    state\n    dismissed\n    reason\n    claimedAt\n    trialStartsAt\n    moves\n    firstPaymentAt\n  }\n": types.CampaignOfferFieldsFragmentDoc,
    "\n  query MyCampaignOffers {\n    myCampaignOffers {\n      ...CampaignOfferFields\n    }\n  }\n": types.MyCampaignOffersDocument,
    "\n  mutation ClaimCampaignOffer($campaignId: String!) {\n    claimCampaignOffer(campaignId: $campaignId) {\n      offer {\n        ...CampaignOfferFields\n      }\n      checkout {\n        transactionId\n        checkoutUrl\n        provider\n      }\n    }\n  }\n": types.ClaimCampaignOfferDocument,
    "\n  mutation DismissCampaignOffer($campaignId: String!) {\n    dismissCampaignOffer(campaignId: $campaignId)\n  }\n": types.DismissCampaignOfferDocument,
    "\n  fragment CampaignRuleFields on CampaignRule {\n    id\n    name\n    event\n    enabled\n    oncePerAccount\n    startsAt\n    endsAt\n    givesCampaignId\n    givesTrigger\n    json\n    fired\n    lastFiredAt\n    createdAt\n    updatedAt\n  }\n": types.CampaignRuleFieldsFragmentDoc,
    "\n  query CampaignRules {\n    campaignRules {\n      ...CampaignRuleFields\n    }\n  }\n": types.CampaignRulesDocument,
    "\n  query CampaignRuleCatalog {\n    campaignRuleCatalog {\n      version\n      events {\n        name\n        description\n        template\n        fields {\n          name\n          kind\n          description\n          ops\n          values\n        }\n      }\n    }\n  }\n": types.CampaignRuleCatalogDocument,
    "\n  query ValidateCampaignRule($json: String!) {\n    validateCampaignRule(json: $json) {\n      ok\n      problems {\n        path\n        message\n      }\n      json\n      notes\n    }\n  }\n": types.ValidateCampaignRuleDocument,
    "\n  mutation ImportCampaignRule($json: String!) {\n    importCampaignRule(json: $json) {\n      ...CampaignRuleFields\n    }\n  }\n": types.ImportCampaignRuleDocument,
    "\n  mutation SetCampaignRuleEnabled($id: String!, $enabled: Boolean!) {\n    setCampaignRuleEnabled(id: $id, enabled: $enabled) {\n      ...CampaignRuleFields\n    }\n  }\n": types.SetCampaignRuleEnabledDocument,
    "\n  mutation DeleteCampaignRule($id: String!) {\n    deleteCampaignRule(id: $id)\n  }\n": types.DeleteCampaignRuleDocument,
    "\n  query Channel($platform: Platform!, $login: String!) {\n    channelByLogin(platform: $platform, login: $login) {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.ChannelDocument,
    "\n  query ChannelActivatableSets($platform: Platform!, $id: String!) {\n    channelActivatableSets(platform: $platform, id: $id) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      sets {\n        id\n        name\n        visibility\n        capacity\n        slotsUsed\n      }\n    }\n  }\n": types.ChannelActivatableSetsDocument,
    "\n  fragment CosmeticImageFields on CosmeticImage {\n    id\n    kind\n    host\n    animated\n    ready\n    width\n    height\n    files {\n      name\n      width\n      height\n      isStatic\n    }\n  }\n": types.CosmeticImageFieldsFragmentDoc,
    "\n  fragment BadgeFields on Badge {\n    id\n    name\n    tooltip\n    requiresSubscription\n    createdAt\n    image {\n      ...CosmeticImageFields\n    }\n  }\n": types.BadgeFieldsFragmentDoc,
    "\n  fragment PaintFields on Paint {\n    id\n    name\n    kind\n    requiresSubscription\n    createdAt\n    angle\n    repeat\n    shape\n    color\n    stops {\n      at\n      color\n    }\n    shadows {\n      x\n      y\n      radius\n      color\n    }\n    image {\n      ...CosmeticImageFields\n    }\n  }\n": types.PaintFieldsFragmentDoc,
    "\n  query Cosmetics {\n    cosmetics {\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      fonts {\n        id\n        name\n        url\n      }\n    }\n  }\n": types.CosmeticsDocument,
    "\n  query UserCosmetics($platform: Platform!, $userIds: [String!]!) {\n    userCosmetics(platform: $platform, userIds: $userIds) {\n      platformUserId\n      badgeId\n      paintId\n      fontId\n    }\n  }\n": types.UserCosmeticsDocument,
    "\n  query AccountCosmetics($accountIds: [String!]!) {\n    accountCosmetics(accountIds: $accountIds, withNameColor: true) {\n      accountId\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n      fontId\n      nameColor\n    }\n  }\n": types.AccountCosmeticsDocument,
    "\n  query AccountProfile($accountId: String!) {\n    accountProfile(accountId: $accountId) {\n      account {\n        id\n        displayName\n        avatar\n        avatarCustom {\n          animated\n        }\n      }\n      identities {\n        platform\n        login\n        displayName\n        platformUserId\n      }\n      roles {\n        id\n        name\n        color\n      }\n      roleColor\n      activeSets {\n        platform\n        login\n        setId\n        setName\n      }\n      editors {\n        id\n        displayName\n        avatar\n      }\n      createdAt\n    }\n  }\n": types.AccountProfileDocument,
    "\n  query CosmeticCollection($accountId: String!) {\n    cosmeticCollection(accountId: $accountId) {\n      accountId\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n    }\n  }\n": types.CosmeticCollectionDocument,
    "\n  query MyCosmetics($accountId: String) {\n    myCosmetics(accountId: $accountId) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      badgeId\n      paintId\n      fontId\n      canUseFonts\n      subscribed\n      subscriptionEndsAt\n      lockedBadgeIds\n      lockedPaintIds\n      rewardBadgeIds\n      rewardPaintIds\n    }\n  }\n": types.MyCosmeticsDocument,
    "\n  mutation SelectBadge($badgeId: String, $ownerId: String) {\n    selectCosmetics(badgeId: $badgeId, ownerId: $ownerId) {\n      badgeId\n      paintId\n    }\n  }\n": types.SelectBadgeDocument,
    "\n  mutation SelectPaint($paintId: String, $ownerId: String) {\n    selectCosmetics(paintId: $paintId, ownerId: $ownerId) {\n      badgeId\n      paintId\n    }\n  }\n": types.SelectPaintDocument,
    "\n  mutation SelectFont($fontId: String, $ownerId: String) {\n    selectCosmetics(fontId: $fontId, ownerId: $ownerId) {\n      fontId\n    }\n  }\n": types.SelectFontDocument,
    "\n  query CosmeticImage($id: String!) {\n    cosmeticImage(id: $id) {\n      ...CosmeticImageFields\n    }\n  }\n": types.CosmeticImageDocument,
    "\n  query CosmeticCounts {\n    cosmeticCounts {\n      badges {\n        id\n        owners\n      }\n      paints {\n        id\n        owners\n      }\n    }\n  }\n": types.CosmeticCountsDocument,
    "\n  query Entitlements($kind: CosmeticKind!, $accountId: String, $cosmeticId: String, $page: Int, $perPage: Int) {\n    cosmeticEntitlements(kind: $kind, accountId: $accountId, cosmeticId: $cosmeticId, page: $page, perPage: $perPage) {\n      total\n      items {\n        account {\n          id\n          displayName\n          avatar\n        }\n        kind\n        cosmeticId\n        source\n        reason\n        grantedBy {\n          id\n          displayName\n        }\n        grantedAt\n      }\n    }\n  }\n": types.EntitlementsDocument,
    "\n  mutation CreateBadge($input: CreateBadgeInput!) {\n    createBadge(input: $input) {\n      ...BadgeFields\n    }\n  }\n": types.CreateBadgeDocument,
    "\n  mutation UpdateBadge($id: String!, $input: UpdateBadgeInput!) {\n    updateBadge(id: $id, input: $input) {\n      ...BadgeFields\n    }\n  }\n": types.UpdateBadgeDocument,
    "\n  query BadgeSiteNames {\n    badgeSiteNames {\n      badgeId\n      siteName\n    }\n  }\n": types.BadgeSiteNamesDocument,
    "\n  mutation SetBadgeSiteName($badgeId: String!, $siteName: String) {\n    setBadgeSiteName(badgeId: $badgeId, siteName: $siteName) {\n      badgeId\n      siteName\n    }\n  }\n": types.SetBadgeSiteNameDocument,
    "\n  mutation RemakeCosmeticImage($id: String!) {\n    remakeCosmeticImage(id: $id) {\n      ...CosmeticImageFields\n    }\n  }\n": types.RemakeCosmeticImageDocument,
    "\n  mutation DeleteBadge($id: String!) {\n    deleteBadge(id: $id)\n  }\n": types.DeleteBadgeDocument,
    "\n  mutation SetCosmeticRequiresSubscription($kind: CosmeticKind!, $id: String!, $required: Boolean!) {\n    setCosmeticRequiresSubscription(kind: $kind, id: $id, required: $required)\n  }\n": types.SetCosmeticRequiresSubscriptionDocument,
    "\n  mutation DeletePaint($id: String!) {\n    deletePaint(id: $id)\n  }\n": types.DeletePaintDocument,
    "\n  mutation GrantCosmetic($input: GrantCosmeticInput!) {\n    grantCosmetic(input: $input) {\n      cosmeticId\n    }\n  }\n": types.GrantCosmeticDocument,
    "\n  mutation RevokeCosmetic($accountId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $reason: String) {\n    revokeCosmetic(accountId: $accountId, kind: $kind, cosmeticId: $cosmeticId, reason: $reason)\n  }\n": types.RevokeCosmeticDocument,
    "\n  query AccountAllCosmetics($accountId: String!) {\n    accountAllCosmetics(accountId: $accountId) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": types.AccountAllCosmeticsDocument,
    "\n  mutation SetAllCosmetics($accountId: String!, $enabled: Boolean!) {\n    setAllCosmetics(accountId: $accountId, enabled: $enabled) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": types.SetAllCosmeticsDocument,
    "\n  fragment DeckCosmeticsFields on DeckCosmetics {\n    available\n    twitchId\n    picked\n    shown\n    badges {\n      id\n      title\n      number\n      animated\n      images {\n        size\n        url\n      }\n      animatedImages {\n        size\n        url\n      }\n    }\n    plus {\n      active\n      status\n      shown\n      live {\n        size\n        url\n      }\n    }\n  }\n": types.DeckCosmeticsFieldsFragmentDoc,
    "\n  query MyDeckCosmetics($twitchId: String) {\n    myDeckCosmetics(twitchId: $twitchId) {\n      ...DeckCosmeticsFields\n    }\n  }\n": types.MyDeckCosmeticsDocument,
    "\n  mutation PickDeckBadge($twitchId: String!, $badge: String) {\n    pickDeckBadge(twitchId: $twitchId, badge: $badge) {\n      ...DeckCosmeticsFields\n    }\n  }\n": types.PickDeckBadgeDocument,
    "\n  fragment StaffDeveloperAppFields on StaffDeveloperApp {\n    id\n    clientId\n    name\n    description\n    homepage\n    owner {\n      id\n      displayName\n      avatar\n    }\n    status\n    scopes\n    blockedScopes\n    deviceSignIn\n    redirectPath\n    redirectUris\n    createdAt\n    updatedAt\n    lastUsedAt\n    users\n    revokedAt\n    revokedReason\n    revokedBy {\n      id\n      displayName\n    }\n  }\n": types.StaffDeveloperAppFieldsFragmentDoc,
    "\n  query DeveloperApps($page: Int!, $perPage: Int!, $filter: DeveloperAppFilter, $sort: DeveloperAppSort!) {\n    developerApps(page: $page, perPage: $perPage, filter: $filter, sort: $sort) {\n      items {\n        ...StaffDeveloperAppFields\n      }\n      total\n      page\n      perPage\n    }\n  }\n": types.DeveloperAppsDocument,
    "\n  query DeveloperApp($id: String!) {\n    developerApp(id: $id) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": types.DeveloperAppDocument,
    "\n  query DeveloperAppStats($id: String!, $days: Int!) {\n    developerAppStats(id: $id, days: $days) {\n      users\n      sessions\n      activeWeek\n      activeMonth\n      countedFrom\n      days {\n        day\n        requests\n        signIns\n        refused\n      }\n      scopes {\n        scope\n        users\n        uses\n      }\n    }\n  }\n": types.DeveloperAppStatsDocument,
    "\n  mutation RevokeDeveloperApp($id: String!, $reason: String) {\n    revokeDeveloperApp(id: $id, reason: $reason) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": types.RevokeDeveloperAppDocument,
    "\n  mutation RestoreDeveloperApp($id: String!) {\n    restoreDeveloperApp(id: $id) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": types.RestoreDeveloperAppDocument,
    "\n  mutation SetDeveloperAppScopes($id: String!, $scopes: [String!]!) {\n    setDeveloperAppScopes(id: $id, scopes: $scopes) {\n      ...StaffDeveloperAppFields\n    }\n  }\n": types.SetDeveloperAppScopesDocument,
    "\n  query MyApiKeys {\n    myApiKeys {\n      id\n      name\n      prefix\n      createdAt\n      lastUsedAt\n      usage {\n        day\n        requests\n      }\n    }\n  }\n": types.MyApiKeysDocument,
    "\n  mutation CreateApiKey($name: String!) {\n    createApiKey(name: $name) {\n      key\n      apiKey {\n        id\n        name\n        prefix\n        createdAt\n        lastUsedAt\n        usage {\n          day\n          requests\n        }\n      }\n    }\n  }\n": types.CreateApiKeyDocument,
    "\n  mutation RevokeApiKey($id: String!) {\n    revokeApiKey(id: $id)\n  }\n": types.RevokeApiKeyDocument,
    "\n  fragment DeveloperAppFields on DeveloperApp {\n    id\n    clientId\n    name\n    description\n    homepage\n    scopes\n    deviceSignIn\n    redirectPath\n    redirectUris\n    createdAt\n    updatedAt\n    revokedAt\n    revokedReason\n    blockedScopes\n  }\n": types.DeveloperAppFieldsFragmentDoc,
    "\n  query MyApps {\n    myApps {\n      ...DeveloperAppFields\n    }\n  }\n": types.MyAppsDocument,
    "\n  mutation CreateApp($input: DeveloperAppInput!) {\n    createApp(input: $input) {\n      ...DeveloperAppFields\n    }\n  }\n": types.CreateAppDocument,
    "\n  mutation UpdateApp($id: String!, $input: DeveloperAppInput!) {\n    updateApp(id: $id, input: $input) {\n      ...DeveloperAppFields\n    }\n  }\n": types.UpdateAppDocument,
    "\n  mutation DeleteApp($id: String!) {\n    deleteApp(id: $id)\n  }\n": types.DeleteAppDocument,
    "\n  fragment WebhookFields on Webhook {\n    id\n    url\n    events\n    enabled\n    disabledReason\n    failedDeliveries\n    createdAt\n  }\n": types.WebhookFieldsFragmentDoc,
    "\n  query ChannelWebhooks($platform: Platform!, $id: String!) {\n    channelWebhooks(platform: $platform, id: $id) {\n      ...WebhookFields\n    }\n  }\n": types.ChannelWebhooksDocument,
    "\n  mutation CreateWebhook($platform: Platform!, $id: String!, $input: CreateWebhookInput!) {\n    createWebhook(platform: $platform, id: $id, input: $input) {\n      secret\n      webhook {\n        ...WebhookFields\n      }\n    }\n  }\n": types.CreateWebhookDocument,
    "\n  mutation UpdateWebhook($id: String!, $input: UpdateWebhookInput!) {\n    updateWebhook(id: $id, input: $input) {\n      ...WebhookFields\n    }\n  }\n": types.UpdateWebhookDocument,
    "\n  mutation DeleteWebhook($id: String!) {\n    deleteWebhook(id: $id)\n  }\n": types.DeleteWebhookDocument,
    "\n  mutation RotateWebhookSecret($id: String!) {\n    rotateWebhookSecret(id: $id) {\n      secret\n      webhook {\n        ...WebhookFields\n      }\n    }\n  }\n": types.RotateWebhookSecretDocument,
    "\n  mutation TestWebhook($id: String!) {\n    testWebhook(id: $id) {\n      id\n      state\n    }\n  }\n": types.TestWebhookDocument,
    "\n  query WebhookDeliveries($id: String!) {\n    webhookDeliveries(id: $id) {\n      id\n      eventType\n      eventId\n      state\n      attempts\n      responseStatus\n      error\n      durationMs\n      createdAt\n      finishedAt\n    }\n  }\n": types.WebhookDeliveriesDocument,
    "\n  fragment AccountEditorFields on AccountEditor {\n    account {\n      id\n      displayName\n      avatar\n    }\n    permissions\n    allSets\n    setIds\n    grantedBy {\n      id\n      displayName\n    }\n    grantedAt\n  }\n": types.AccountEditorFieldsFragmentDoc,
    "\n  query Editors {\n    accountEditors {\n      ...AccountEditorFields\n    }\n    editorOf {\n      account {\n        id\n        displayName\n        avatar\n      }\n      permissions\n      allSets\n      setIds\n      grantedAt\n    }\n    mySets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n  }\n": types.EditorsDocument,
    "\n  mutation AddAccountEditor($input: AddAccountEditorInput!) {\n    addAccountEditor(input: $input) {\n      ...AccountEditorFields\n    }\n  }\n": types.AddAccountEditorDocument,
    "\n  mutation UpdateAccountEditor($ownerId: String, $accountId: String!, $permissions: [EditorPermission!]!, $setIds: [String!]) {\n    updateAccountEditor(ownerId: $ownerId, accountId: $accountId, permissions: $permissions, setIds: $setIds) {\n      ...AccountEditorFields\n    }\n  }\n": types.UpdateAccountEditorDocument,
    "\n  mutation RemoveAccountEditor($ownerId: String, $accountId: String!) {\n    removeAccountEditor(ownerId: $ownerId, accountId: $accountId)\n  }\n": types.RemoveAccountEditorDocument,
    "\n  mutation ReportEmote($id: String!, $reason: String!) {\n    reportEmote(id: $id, reason: $reason) {\n      id\n    }\n  }\n": types.ReportEmoteDocument,
    "\n  query MySetNames {\n    mySets {\n      id\n      name\n      kind\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n": types.MySetNamesDocument,
    "\n  query SearchByOwner($owner: String!, $page: Int, $perPage: Int, $sort: EmoteSort, $after: String) {\n    searchEmotes(query: \"\", owner: $owner, page: $page, perPage: $perPage, sort: $sort, after: $after) {\n      total\n      page\n      perPage\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": types.SearchByOwnerDocument,
    "\n  query AdminAccount($accountId: String!) {\n    adminAccount(accountId: $accountId) {\n      id\n      displayName\n      avatar\n      createdAt\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n      identities {\n        platform\n        platformUserId\n        login\n        displayName\n        avatar\n      }\n    }\n  }\n": types.AdminAccountDocument,
    "\n  mutation TransferEmote($id: String!, $toAccountId: String!) {\n    transferEmote(id: $id, toAccountId: $toAccountId) {\n      ...EmoteFields\n    }\n  }\n": types.TransferEmoteDocument,
    "\n  query AccountEmotes($accountId: String!, $page: Int, $perPage: Int, $after: String) {\n    accountEmotes(accountId: $accountId, page: $page, perPage: $perPage, after: $after) {\n      total\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": types.AccountEmotesDocument,
    "\n  query AccountReports($accountId: String!) {\n    accountReports(accountId: $accountId) {\n      about {\n        ...ReportFields\n      }\n      by {\n        ...ReportFields\n      }\n    }\n  }\n": types.AccountReportsDocument,
    "\n  query PublicAccount($id: String!) {\n    account(id: $id) {\n      id\n      displayName\n      avatar\n    }\n  }\n": types.PublicAccountDocument,
    "\n  query EmoteChannels($id: String!, $limit: Int, $offset: Int) {\n    emoteChannels(id: $id, limit: $limit, offset: $offset) {\n      platform\n      login\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.EmoteChannelsDocument,
    "\n  mutation RestoreEmote($id: String!) {\n    restoreEmote(id: $id) {\n      id\n      name\n    }\n  }\n": types.RestoreEmoteDocument,
    "\n  query EmoteChannelUses($id: String!, $limit: Int, $offset: Int) {\n    emoteChannelUses(id: $id, limit: $limit, offset: $offset, perAccount: true) {\n      setId\n      setName\n      alias\n      aliases\n      addedAt\n      channel {\n        platform\n        login\n        account {\n          id\n          displayName\n          avatar\n        }\n      }\n      others {\n        setId\n        setName\n        alias\n        aliases\n        channel {\n          platform\n          login\n        }\n      }\n    }\n  }\n": types.EmoteChannelUsesDocument,
    "\n  query EmoteLifecycle($emoteId: String!, $before: String, $limit: Int) {\n    emoteLifecycle(emoteId: $emoteId, before: $before, limit: $limit) {\n      next\n      entries {\n        id\n        kind\n        at\n        detail\n        previous\n        actor {\n          id\n          displayName\n          avatar\n        }\n      }\n    }\n  }\n": types.EmoteLifecycleDocument,
    "\n  mutation EmoteReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {\n    reviewApprovals(ids: $ids, input: $input, seen: $seen, idempotencyKey: $idempotencyKey) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": types.EmoteReviewApprovalsDocument,
    "\n  mutation RequestEmoteListing($id: String!) {\n    requestEmoteListing(id: $id) {\n      ...EmoteFields\n    }\n  }\n": types.RequestEmoteListingDocument,
    "\n  query EmoteMergePreview($id: String!, $intoId: String!) {\n    emoteMergePreview(id: $id, intoId: $intoId) {\n      source {\n        ...EmoteFields\n      }\n      target {\n        ...EmoteFields\n      }\n      followed\n      moves\n      collapses {\n        setId\n        setName\n        keptName\n        droppedName\n      }\n      dropped\n    }\n  }\n": types.EmoteMergePreviewDocument,
    "\n  mutation MergeEmote($id: String!, $intoId: String!) {\n    mergeEmote(id: $id, intoId: $intoId) {\n      sourceId\n      target {\n        ...EmoteFields\n      }\n      moved\n      collapsed {\n        setId\n        setName\n        keptName\n        droppedName\n      }\n      dropped\n    }\n  }\n": types.MergeEmoteDocument,
    "\n  query EmoteSlotRules {\n    emoteSlotSettings {\n      base\n      step\n      max\n    }\n  }\n": types.EmoteSlotRulesDocument,
    "\n  query EmoteSlotSettings {\n    emoteSlotSettings {\n      base\n      step\n      max\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n  }\n": types.EmoteSlotSettingsDocument,
    "\n  query EmoteSlotPreview($input: EmoteSlotSettingsInput!) {\n    emoteSlotPreview(input: $input) {\n      accounts\n      sets\n      kept\n    }\n  }\n": types.EmoteSlotPreviewDocument,
    "\n  mutation SetEmoteSlotSettings($input: EmoteSlotSettingsInput!) {\n    setEmoteSlotSettings(input: $input) {\n      settings {\n        base\n        step\n        max\n        updatedAt\n        updatedBy {\n          id\n          displayName\n        }\n      }\n      accounts\n      sets\n    }\n  }\n": types.SetEmoteSlotSettingsDocument,
    "\n  fragment EmoteFields on Emote {\n    id\n    name\n    state\n    processing\n    animated\n    tags\n    host\n    createdAt\n    channelCount\n    visibility\n    approvals {\n      publicListing\n      personalUse\n      listingRequested\n    }\n    flags {\n      zeroWidth\n      private\n      wide\n    }\n    owner {\n      id\n      displayName\n      avatar\n    }\n    deleted {\n      at\n    }\n    files {\n      name\n      format\n      scale\n      width\n      height\n      size\n      isStatic\n    }\n  }\n": types.EmoteFieldsFragmentDoc,
    "\n  query Search(\n    $query: String!\n    $animated: Boolean\n    $page: Int\n    $perPage: Int\n    $sort: EmoteSort\n    $flags: [EmoteFlag!]\n    $tags: [String!]\n    $exact: Boolean\n    $window: TrendingWindow\n    $after: String\n    $includeDeleted: Boolean\n  ) {\n    searchEmotes(\n      query: $query\n      animated: $animated\n      page: $page\n      perPage: $perPage\n      sort: $sort\n      flags: $flags\n      tags: $tags\n      exact: $exact\n      window: $window\n      after: $after\n      includeDeleted: $includeDeleted\n    ) {\n      total\n      page\n      perPage\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": types.SearchDocument,
    "\n  query FindPeople($query: String!, $page: Int, $perPage: Int, $after: String) {\n    searchAccounts(query: $query, page: $page, perPage: $perPage, after: $after) {\n      total\n      page\n      perPage\n      next\n      items {\n        account {\n          id\n          displayName\n          avatar\n        }\n        identities {\n          platform\n          login\n          displayName\n        }\n      }\n    }\n  }\n": types.FindPeopleDocument,
    "\n  query Emote($id: String!) {\n    emote(id: $id) {\n      ...EmoteFields\n      mergedInto\n      deleted {\n        at\n        restorableUntil\n        by {\n          id\n          displayName\n          avatar\n        }\n      }\n    }\n  }\n": types.EmoteDocument,
    "\n  query EmoteTrending($id: String!, $window: TrendingWindow) {\n    emoteTrending(id: $id, window: $window) {\n      rank\n      channels\n      window\n    }\n  }\n": types.EmoteTrendingDocument,
    "\n  query EventPage($slug: String!) {\n    event(slug: $slug) {\n      id\n      slug\n      title\n      description\n      banner {\n        ...CosmeticImageFields\n      }\n      state\n      claimFrom\n      claimUntil\n      claimRoleName\n      claimOpen\n      holderCount\n      held\n      set {\n        id\n        name\n        capacity\n        emotes {\n          name\n          zeroWidth\n          addedAt\n          emote {\n            ...EmoteFields\n          }\n        }\n      }\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      giftGoals {\n        giftsNeeded\n        countsFrom\n        countsUntil\n        cosmetics {\n          kind\n          id\n          name\n          badge {\n            ...BadgeFields\n          }\n          paint {\n            ...PaintFields\n          }\n        }\n      }\n    }\n  }\n": types.EventPageDocument,
    "\n  query MyEventGiftProgress($eventId: String!) {\n    myEventGiftProgress(eventId: $eventId) {\n      gifts\n      goals {\n        goalId\n        giftsNeeded\n        gifts\n        reached\n      }\n    }\n  }\n": types.MyEventGiftProgressDocument,
    "\n  query AccountEventSets($accountId: String!) {\n    accountEventSets(accountId: $accountId) {\n      event {\n        id\n        slug\n        title\n        state\n      }\n      set {\n        id\n        name\n        kind\n        capacity\n        slotsUsed\n        emotes {\n          name\n          emote {\n            ...EmoteFields\n          }\n        }\n      }\n      source\n      earnedAt\n    }\n  }\n": types.AccountEventSetsDocument,
    "\n  mutation ClaimEvent($eventId: String!) {\n    claimEvent(eventId: $eventId) {\n      id\n      held\n      holderCount\n      claimOpen\n    }\n  }\n": types.ClaimEventDocument,
    "\n  fragment GlobalSetsFields on GlobalSets {\n    activeId\n    returnSetId\n    returnAt\n    sets {\n      id\n      name\n      emoteCount\n      capacity\n      active\n      createdAt\n    }\n    schedule {\n      setId\n      startsAt\n      endsAt\n      revertSetId\n    }\n  }\n": types.GlobalSetsFieldsFragmentDoc,
    "\n  query GlobalSets {\n    globalSets {\n      ...GlobalSetsFields\n    }\n  }\n": types.GlobalSetsDocument,
    "\n  mutation CreateGlobalSet($name: String!, $copyFrom: String) {\n    createGlobalSet(name: $name, copyFrom: $copyFrom) {\n      id\n      name\n    }\n  }\n": types.CreateGlobalSetDocument,
    "\n  mutation SetActiveGlobalSet($id: String!) {\n    setActiveGlobalSet(id: $id, keepSchedule: true) {\n      ...GlobalSetsFields\n    }\n  }\n": types.SetActiveGlobalSetDocument,
    "\n  mutation ScheduleGlobalSet($id: String!, $startsAt: String!, $endsAt: String) {\n    scheduleGlobalSet(id: $id, startsAt: $startsAt, endsAt: $endsAt) {\n      ...GlobalSetsFields\n    }\n  }\n": types.ScheduleGlobalSetDocument,
    "\n  mutation CancelGlobalSetSchedule {\n    cancelGlobalSetSchedule {\n      ...GlobalSetsFields\n    }\n  }\n": types.CancelGlobalSetScheduleDocument,
    "\n  fragment ImportJobFields on ImportJob {\n    id\n    provider\n    state\n    total\n    done\n    imported\n    skipped\n    failed\n    error\n    createdAt\n    finishedAt\n    items {\n      externalId\n      name\n      outcome\n      reason\n      emoteId\n    }\n  }\n": types.ImportJobFieldsFragmentDoc,
    "\n  query ImportSources {\n    importSources {\n      provider\n      name\n      available\n      reason\n      message\n      importable\n      alreadyImported\n      note\n      runningJobId\n    }\n  }\n": types.ImportSourcesDocument,
    "\n  query ImportPreview($provider: ImportProvider!) {\n    importPreview(provider: $provider) {\n      provider\n      note\n      maxPerImport\n      emotes {\n        externalId\n        name\n        tags\n        animated\n        width\n        height\n        originListing\n        originPersonal\n        publicListing\n        personalUse\n        personalReason\n        private\n        zeroWidth\n        notes\n        previewUrl\n        alreadyImported\n        emoteId\n        checked\n      }\n    }\n  }\n": types.ImportPreviewDocument,
    "\n  mutation StartImport($input: StartImportInput!) {\n    startImport(input: $input) {\n      ...ImportJobFields\n    }\n  }\n": types.StartImportDocument,
    "\n  query ImportJob($id: String!) {\n    importJob(id: $id) {\n      ...ImportJobFields\n    }\n  }\n": types.ImportJobDocument,
    "\n  mutation DismissImportPrompt {\n    dismissImportPrompt\n  }\n": types.DismissImportPromptDocument,
    "\n  fragment IssuedTokenFields on IssuedToken {\n    id\n    name\n    createdAt\n    expiresAt\n    expired\n    revealedAt\n    lastUsedAt\n  }\n": types.IssuedTokenFieldsFragmentDoc,
    "\n  query MyIssuedTokens {\n    myIssuedTokens {\n      ...IssuedTokenFields\n    }\n  }\n": types.MyIssuedTokensDocument,
    "\n  mutation RevealIssuedToken($id: String!) {\n    revealIssuedToken(id: $id) {\n      token\n      issuedToken {\n        ...IssuedTokenFields\n      }\n    }\n  }\n": types.RevealIssuedTokenDocument,
    "\n  mutation RevokeIssuedToken($id: String!) {\n    revokeIssuedToken(id: $id)\n  }\n": types.RevokeIssuedTokenDocument,
    "\n  query AccountIssuedTokens($accountId: String!) {\n    accountIssuedTokens(accountId: $accountId) {\n      ...IssuedTokenFields\n      createdById\n    }\n  }\n": types.AccountIssuedTokensDocument,
    "\n  mutation CreateIssuedToken($accountId: String!, $input: IssuedTokenInput!) {\n    createIssuedToken(accountId: $accountId, input: $input) {\n      ...IssuedTokenFields\n      createdById\n    }\n  }\n": types.CreateIssuedTokenDocument,
    "\n  mutation DeleteIssuedToken($id: String!) {\n    deleteIssuedToken(id: $id)\n  }\n": types.DeleteIssuedTokenDocument,
    "\n  fragment IpRestrictionFields on IpRestriction {\n    id\n    address\n    kind\n    reason\n    endsAt\n    createdAt\n    createdBy\n  }\n": types.IpRestrictionFieldsFragmentDoc,
    "\n  query LinkedAccounts($accountId: String!) {\n    linkedAccounts(accountId: $accountId) {\n      account {\n        id\n        displayName\n      }\n      confidence\n      reasons {\n        kind\n        address\n        sameDevice\n        accounts\n        lastSeenAt\n      }\n      createdAt\n      blocked\n      uploadsBlocked\n      deleted\n    }\n  }\n": types.LinkedAccountsDocument,
    "\n  query AccountAddresses($accountId: String!) {\n    accountAddresses(accountId: $accountId) {\n      address\n      firstSeenAt\n      lastSeenAt\n      accounts\n      restrictions {\n        ...IpRestrictionFields\n      }\n    }\n  }\n": types.AccountAddressesDocument,
    "\n  query IpRestrictions {\n    ipRestrictions {\n      ...IpRestrictionFields\n    }\n  }\n": types.IpRestrictionsDocument,
    "\n  mutation PlaceIpRestriction($input: IpRestrictionInput!) {\n    placeIpRestriction(input: $input) {\n      ...IpRestrictionFields\n    }\n  }\n": types.PlaceIpRestrictionDocument,
    "\n  mutation LiftIpRestriction($id: String!) {\n    liftIpRestriction(id: $id)\n  }\n": types.LiftIpRestrictionDocument,
    "\n  query EmoteModifiers($ids: [ID!]!, $perPage: Int) {\n    emoteModifiers {\n      code\n      name\n      moving\n    }\n    featured: emotes(ids: $ids) {\n      id\n      name\n      host\n      animated\n      processing\n      flags {\n        wide\n        zeroWidth\n      }\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n    searchEmotes(query: \"\", perPage: $perPage, animated: false) {\n      items {\n        id\n        name\n        host\n        animated\n        processing\n        flags {\n          wide\n          zeroWidth\n        }\n        files {\n          name\n          width\n          height\n          isStatic\n        }\n      }\n    }\n  }\n": types.EmoteModifiersDocument,
    "\n  query MyChannels {\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      modifiers\n      account {\n        id\n        displayName\n      }\n    }\n    mySets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      modifiers\n      account {\n        id\n        displayName\n      }\n    }\n    editorSets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n    editorOf {\n      account {\n        id\n      }\n      permissions\n    }\n  }\n": types.MyChannelsDocument,
    "\n  mutation UpdateChannel($platform: Platform!, $id: String!, $input: UpdateChannelSettingsInput!) {\n    updateChannelSettings(platform: $platform, id: $id, input: $input) {\n      activeSetId\n      allowPersonalEmotes\n      modifiers\n    }\n  }\n": types.UpdateChannelDocument,
    "\n  query MyEmotes($page: Int, $perPage: Int) {\n    myEmotes(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n": types.MyEmotesDocument,
    "\n  mutation UpdateEmote($id: String!, $input: UpdateEmoteInput!) {\n    updateEmote(id: $id, input: $input) {\n      ...EmoteFields\n    }\n  }\n": types.UpdateEmoteDocument,
    "\n  mutation DeleteEmote($id: String!) {\n    deleteEmote(id: $id)\n  }\n": types.DeleteEmoteDocument,
    "\n  query NameRules {\n    nameRules {\n      scripts {\n        id\n        name\n        sample\n        enabled\n      }\n      symbols\n      updatedAt\n      updatedBy {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.NameRulesDocument,
    "\n  mutation SetNameScripts($blocked: [String!]!) {\n    setNameScripts(blocked: $blocked) {\n      scripts {\n        id\n        name\n        sample\n        enabled\n      }\n      symbols\n      updatedAt\n      updatedBy {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.SetNameScriptsDocument,
    "\n  fragment OfflineScreenFields on OfflineScreen {\n    id\n    state\n    progress\n    errorCode\n    error\n    animated\n    width\n    height\n    durationMs\n    flashing\n    createdAt\n    posterUrl\n    files {\n      height\n      url\n      bytes\n    }\n  }\n": types.OfflineScreenFieldsFragmentDoc,
    "\n  fragment MyOfflineScreensFields on MyOfflineScreens {\n    enabled\n    subscribed\n    twitch\n    kick\n    uploadsLeft\n    current {\n      ...OfflineScreenFields\n    }\n    history {\n      ...OfflineScreenFields\n    }\n    blocked {\n      until\n    }\n    limits {\n      maxBytes\n      minDurationMs\n      maxDurationMs\n      minWidth\n      minHeight\n      maxWidth\n      maxHeight\n      history\n      uploadsPerDay\n      formats\n    }\n  }\n": types.MyOfflineScreensFieldsFragmentDoc,
    "\n  query MyOfflineScreens {\n    myOfflineScreens {\n      ...MyOfflineScreensFields\n    }\n  }\n": types.MyOfflineScreensDocument,
    "\n  mutation SetOfflineScreen($id: String) {\n    setOfflineScreen(id: $id) {\n      ...MyOfflineScreensFields\n    }\n  }\n": types.SetOfflineScreenDocument,
    "\n  mutation SetOfflineScreenPlatforms($twitch: Boolean, $kick: Boolean) {\n    setOfflineScreenPlatforms(twitch: $twitch, kick: $kick) {\n      ...MyOfflineScreensFields\n    }\n  }\n": types.SetOfflineScreenPlatformsDocument,
    "\n  mutation DeleteOfflineScreen($id: String!) {\n    deleteOfflineScreen(id: $id) {\n      ...MyOfflineScreensFields\n    }\n  }\n": types.DeleteOfflineScreenDocument,
    "\n  fragment AdminOfflineScreenFields on AdminOfflineScreen {\n    shown\n    screens\n    current {\n      ...OfflineScreenFields\n    }\n    restriction {\n      id\n      until\n      reason\n      createdAt\n      createdBy {\n        id\n        displayName\n      }\n    }\n  }\n": types.AdminOfflineScreenFieldsFragmentDoc,
    "\n  query AccountOfflineScreen($accountId: String!) {\n    accountOfflineScreen(accountId: $accountId) {\n      ...AdminOfflineScreenFields\n    }\n  }\n": types.AccountOfflineScreenDocument,
    "\n  mutation RemoveAccountOfflineScreen($accountId: String!, $id: String, $reason: String!) {\n    removeAccountOfflineScreen(accountId: $accountId, id: $id, reason: $reason)\n  }\n": types.RemoveAccountOfflineScreenDocument,
    "\n  mutation RestrictOfflineScreenUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {\n    restrictOfflineScreenUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {\n      ...AdminOfflineScreenFields\n    }\n  }\n": types.RestrictOfflineScreenUploadsDocument,
    "\n  mutation LiftOfflineScreenRestriction($accountId: String!) {\n    liftOfflineScreenRestriction(accountId: $accountId) {\n      ...AdminOfflineScreenFields\n    }\n  }\n": types.LiftOfflineScreenRestrictionDocument,
    "\n  query OfflineScreenQueue($tab: OfflineScreenTab!, $after: String, $perPage: Int) {\n    offlineScreenQueue(tab: $tab, after: $after, perPage: $perPage) {\n      next\n      items {\n        id\n        at\n        framesUrl\n        shown\n        openReports\n        reasons\n        sha256\n        blocked\n        account {\n          id\n          displayName\n          avatar\n        }\n        removedBy {\n          id\n          displayName\n        }\n        screen {\n          ...OfflineScreenFields\n        }\n      }\n    }\n  }\n": types.OfflineScreenQueueDocument,
    "\n  query BlockedOfflineScreens {\n    blockedOfflineScreens {\n      total\n      items {\n        sha256\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n": types.BlockedOfflineScreensDocument,
    "\n  mutation LiftOfflineScreenBlock($sha256: String!) {\n    liftOfflineScreenBlock(sha256: $sha256)\n  }\n": types.LiftOfflineScreenBlockDocument,
    "\n  query PersonalLists {\n    hiddenEmotes {\n      emoteId\n    }\n    hiddenCreators {\n      accountId\n    }\n  }\n": types.PersonalListsDocument,
    "\n  query HiddenLists {\n    hiddenEmotes {\n      emoteId\n      hiddenAt\n      emote {\n        ...EmoteFields\n      }\n    }\n    hiddenCreators {\n      accountId\n      hiddenAt\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.HiddenListsDocument,
    "\n  mutation HideEmote($id: String!) {\n    hideEmote(id: $id)\n  }\n": types.HideEmoteDocument,
    "\n  mutation UnhideEmote($id: String!) {\n    unhideEmote(id: $id)\n  }\n": types.UnhideEmoteDocument,
    "\n  mutation HideCreator($accountId: String!) {\n    hideCreator(accountId: $accountId)\n  }\n": types.HideCreatorDocument,
    "\n  mutation UnhideCreator($accountId: String!) {\n    unhideCreator(accountId: $accountId)\n  }\n": types.UnhideCreatorDocument,
    "\n  fragment PlannerFields on PlannerTask {\n    id title notes milestone assigneeId assigneeName deadline status revision\n  }\n": types.PlannerFieldsFragmentDoc,
    "\n  query PlannerTasks {\n    plannerTasks { ...PlannerFields }\n  }\n": types.PlannerTasksDocument,
    "\n  mutation SavePlannerTask($input: PlannerTaskInput!, $id: String, $revision: Int) {\n    savePlannerTask(input: $input, id: $id, revision: $revision) { ...PlannerFields }\n  }\n": types.SavePlannerTaskDocument,
    "\n  mutation DeletePlannerTask($id: String!, $revision: Int!) {\n    deletePlannerTask(id: $id, revision: $revision) { ...PlannerFields }\n  }\n": types.DeletePlannerTaskDocument,
    "\n  query AccountRoles($accountId: String!) {\n    accountRoles(accountId: $accountId) {\n      id\n      name\n      position\n      color\n    }\n  }\n": types.AccountRolesDocument,
    "\n  query AccountEditors($accountId: String) {\n    accountEditors(accountId: $accountId) {\n      ...AccountEditorFields\n    }\n  }\n": types.AccountEditorsDocument,
    "\n  query EditorOf {\n    editorOf {\n      account {\n        id\n        displayName\n        avatar\n      }\n      permissions\n      allSets\n    }\n  }\n": types.EditorOfDocument,
    "\n  query AccountSets($accountId: String!) {\n    accountSets(accountId: $accountId, preview: 12) {\n      id\n      name\n      kind\n      capacity\n      slotsUsed\n      active\n      preview {\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": types.AccountSetsDocument,
    "\n  query ProfileMine {\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n    }\n    mySets {\n      ...SetFields\n    }\n  }\n": types.ProfileMineDocument,
    "\n  query ProfileEdited {\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n    editorSets {\n      ...SetFields\n    }\n  }\n": types.ProfileEditedDocument,
    "\n  fragment ReportedPictureFields on ReportedPicture {\n    sha256\n    current\n    blocked\n    account {\n      id\n      displayName\n      avatar\n    }\n    picture {\n      id\n      state\n      animated\n      width\n      height\n      createdAt\n      files {\n        ...AvatarFiles\n      }\n    }\n  }\n": types.ReportedPictureFieldsFragmentDoc,
    "\n  fragment ReportFields on Report {\n    id\n    kind\n    reason\n    reporterId\n    state\n    resolution\n    createdAt\n    resolvedAt\n    emote {\n      ...EmoteFields\n    }\n    picture {\n      ...ReportedPictureFields\n    }\n    offlineScreen {\n      ...OfflineScreenFields\n    }\n  }\n": types.ReportFieldsFragmentDoc,
    "\n  query ReportQueue($page: Int, $perPage: Int) {\n    reportQueue(page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        kind\n        reason\n        reporterId\n        state\n        createdAt\n        emote {\n          ...EmoteFields\n        }\n        sameFile {\n          id\n          name\n          state\n          deleted\n          owner {\n            id\n            displayName\n          }\n        }\n        picture {\n          ...ReportedPictureFields\n        }\n        offlineScreen {\n          ...OfflineScreenFields\n        }\n      }\n    }\n  }\n": types.ReportQueueDocument,
    "\n  mutation ResolveReport($id: String!, $action: ReportAction!, $note: String, $seenName: String, $seenTags: [String!]) {\n    resolveReport(id: $id, action: $action, note: $note, seenName: $seenName, seenTags: $seenTags) {\n      id\n      state\n    }\n  }\n": types.ResolveReportDocument,
    "\n  mutation ReportPicture($accountId: String!, $reason: String!) {\n    reportPicture(accountId: $accountId, reason: $reason) {\n      id\n    }\n  }\n": types.ReportPictureDocument,
    "\n  query BlockedEmoteFiles($sha256: String, $page: Int, $perPage: Int) {\n    blockedEmoteFiles(sha256: $sha256, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        sha256\n        reason\n        emoteId\n        emoteName\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n": types.BlockedEmoteFilesDocument,
    "\n  mutation LiftEmoteFileBlock($id: String!, $reason: String) {\n    liftEmoteFileBlock(id: $id, reason: $reason)\n  }\n": types.LiftEmoteFileBlockDocument,
    "\n  mutation ReviewEmotes($ids: [String!]!, $verdict: ReviewVerdict!, $visibility: EmoteVisibility, $reason: String, $seen: [SeenEmote!]) {\n    reviewEmotes(ids: $ids, verdict: $verdict, visibility: $visibility, reason: $reason, seen: $seen) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": types.ReviewEmotesDocument,
    "\n  mutation ReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {\n    reviewApprovals(ids: $ids, input: $input, seen: $seen, idempotencyKey: $idempotencyKey) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": types.ReviewApprovalsDocument,
    "\n  mutation RequeueEmotes($ids: [String!]!) {\n    requeueEmotes(ids: $ids) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": types.RequeueEmotesDocument,
    "\n  mutation SetEmoteFlags($id: String!, $input: EmoteFlagsInput!) {\n    setEmoteFlags(id: $id, input: $input) {\n      ...EmoteFields\n    }\n  }\n": types.SetEmoteFlagsDocument,
    "\n  mutation DismissReports($ids: [String!]!, $note: String) {\n    dismissReports(ids: $ids, note: $note) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n": types.DismissReportsDocument,
    "\n  query EmoteDuplicates($emoteId: String!) {\n    emoteDuplicates(emoteId: $emoteId) {\n      sameFile\n      similarity\n      picture\n      emote {\n        ...EmoteFields\n      }\n    }\n  }\n": types.EmoteDuplicatesDocument,
    "\n  query ReviewReasons {\n    reviewReasons\n  }\n": types.ReviewReasonsDocument,
    "\n  mutation SetReviewReasons($reasons: [String!]!) {\n    setReviewReasons(reasons: $reasons)\n  }\n": types.SetReviewReasonsDocument,
    "\n  query AccountsByLogin($logins: [String!]!) {\n    accountsByLogin(logins: $logins) {\n      login\n      problem\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.AccountsByLoginDocument,
    "\n  query EmotesWithSameFile($sha256: String!) {\n    emotesWithSameFile(sha256: $sha256) {\n      id\n      name\n      owner {\n        id\n        displayName\n      }\n    }\n  }\n": types.EmotesWithSameFileDocument,
    "\n  query AdminCounts($review: Boolean!, $reports: Boolean!, $personal: Boolean!, $bugs: Boolean!, $screens: Boolean!) {\n    reviewQueue(page: 1, perPage: 1) @include(if: $review) {\n      total\n      counts {\n        personal\n      }\n    }\n    personalQueue: reviewQueue(page: 1, perPage: 1, filter: { tab: PERSONAL }) @include(if: $personal) {\n      total\n    }\n    reportQueue(page: 1, perPage: 1) @include(if: $reports) {\n      total\n    }\n    bugReportCounts @include(if: $bugs) {\n      open\n      inProgress\n    }\n    reportedOfflineScreens @include(if: $screens)\n    globalSet {\n      id\n    }\n  }\n": types.AdminCountsDocument,
    "\n  query ReviewQueue($page: Int, $perPage: Int, $filter: ReviewQueueFilter, $order: ReviewQueueOrder) {\n    reviewQueue(page: $page, perPage: $perPage, filter: $filter, order: $order) {\n      total\n      counts {\n        pending\n        public\n        limited\n        personal\n      }\n      subscriberIds\n      items {\n        ...EmoteFields\n        uploadCountry\n        uploadRegion\n        nameScript\n        frameCount\n      }\n    }\n  }\n": types.ReviewQueueDocument,
    "\n  query ReviewQueueFacets($filter: ReviewQueueFilter) {\n    reviewQueueFacets(filter: $filter) {\n      regions {\n        key\n        count\n      }\n      countries {\n        key\n        count\n      }\n      scripts {\n        key\n        count\n      }\n    }\n  }\n": types.ReviewQueueFacetsDocument,
    "\n  mutation Approve($id: String!, $visibility: EmoteVisibility, $seenName: String, $seenTags: [String!]) {\n    approveEmote(id: $id, visibility: $visibility, seenName: $seenName, seenTags: $seenTags) {\n      id\n      state\n      visibility\n    }\n  }\n": types.ApproveDocument,
    "\n  query EmoteHistory($emoteId: String!) {\n    emoteHistory(emoteId: $emoteId) {\n      id\n      actorId\n      action\n      before\n      after\n      createdAt\n    }\n  }\n": types.EmoteHistoryDocument,
    "\n  query EmoteNotes($emoteId: String!) {\n    emoteNotes(emoteId: $emoteId) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": types.EmoteNotesDocument,
    "\n  mutation AddEmoteNote($emoteId: String!, $body: String!) {\n    addEmoteNote(emoteId: $emoteId, body: $body) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": types.AddEmoteNoteDocument,
    "\n  mutation DeleteEmoteNote($id: String!) {\n    deleteEmoteNote(id: $id)\n  }\n": types.DeleteEmoteNoteDocument,
    "\n  query ReviewUploaderNames($accountIds: [String!]!) {\n    accountCosmetics(accountIds: $accountIds, withNameColor: true) {\n      accountId\n      paint {\n        ...PaintFields\n      }\n      nameColor\n    }\n  }\n": types.ReviewUploaderNamesDocument,
    "\n  query MyKarma {\n    myKarma {\n      ...KarmaFields\n    }\n  }\n": types.MyKarmaDocument,
    "\n  query AccountKarma($accountId: String!) {\n    accountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n  }\n": types.AccountKarmaDocument,
    "\n  mutation ResetAccountKarma($accountId: String!) {\n    resetAccountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n  }\n": types.ResetAccountKarmaDocument,
    "\n  fragment KarmaHistoryFields on KarmaHistory {\n    events {\n      at\n      kind\n      delta\n      pointsAfter\n      streakAfter\n      emoteId\n      emoteName\n      derived\n    }\n    series {\n      at\n      points\n    }\n  }\n": types.KarmaHistoryFieldsFragmentDoc,
    "\n  query MyKarmaHistory($first: Int) {\n    myKarma {\n      ...KarmaFields\n    }\n    myKarmaHistory(first: $first) {\n      ...KarmaHistoryFields\n    }\n  }\n": types.MyKarmaHistoryDocument,
    "\n  query AccountKarmaHistory($accountId: String!, $first: Int) {\n    accountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n    accountKarmaHistory(accountId: $accountId, first: $first) {\n      ...KarmaHistoryFields\n    }\n  }\n": types.AccountKarmaHistoryDocument,
    "\n  fragment KarmaFields on UploaderKarma {\n    points\n    streak\n    nextApprovalAdds\n    threshold\n    floor\n    instantApproval\n    lastApprovedAt\n    nextDecayAt\n    paused\n  }\n": types.KarmaFieldsFragmentDoc,
    "\n  query AccountInstantApproval($accountId: String!) {\n    accountInstantApproval(accountId: $accountId) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": types.AccountInstantApprovalDocument,
    "\n  mutation SetInstantApproval($accountId: String!, $enabled: Boolean!) {\n    setInstantApproval(accountId: $accountId, enabled: $enabled) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n": types.SetInstantApprovalDocument,
    "\n  fragment RoleFields on Role {\n    id\n    name\n    description\n    position\n    permissions\n    denies\n    public\n    invisible\n    color\n    builtIn\n    locked\n    editable\n    movable\n    lockable\n    assignable\n  }\n": types.RoleFieldsFragmentDoc,
    "\n  query Roles {\n    roles {\n      ...RoleFields\n    }\n    permissions\n  }\n": types.RolesDocument,
    "\n  fragment RoleLimitFields on RoleLimit {\n    key\n    group\n    default\n    max\n    windowSeconds\n    value\n  }\n": types.RoleLimitFieldsFragmentDoc,
    "\n  query LimitDefaults {\n    limitDefaults {\n      ...RoleLimitFields\n    }\n  }\n": types.LimitDefaultsDocument,
    "\n  query RoleLimits($id: String!) {\n    roleLimits(id: $id) {\n      ...RoleLimitFields\n    }\n  }\n": types.RoleLimitsDocument,
    "\n  mutation SetRoleLimits($id: String!, $limits: [RoleLimitInput!]!) {\n    setRoleLimits(id: $id, limits: $limits) {\n      ...RoleLimitFields\n    }\n  }\n": types.SetRoleLimitsDocument,
    "\n  query UploadQuota($ownerId: String) {\n    uploadQuota(ownerId: $ownerId) {\n      accountId\n      pending\n      pendingMax\n      uploadsThisHour\n      uploadsPerHour\n      maxBytes\n      maxSide\n      maxFrames\n      maxFps\n      maxAspect\n      maxTall\n      instantApproval\n    }\n  }\n": types.UploadQuotaDocument,
    "\n  fragment MediaLimitFields on MediaLimits {\n    maxBytes\n    maxSide\n    maxFrames\n    maxFps\n    maxTotalPixels\n    maxDurationMs\n    minSide\n    maxAspect\n    maxTall\n    maxServedSide\n  }\n": types.MediaLimitFieldsFragmentDoc,
    "\n  query PublicLimits {\n    limits {\n      emote { ...MediaLimitFields }\n      badge { ...MediaLimitFields }\n      paint { ...MediaLimitFields }\n      names {\n        emote { min max }\n        set { min max }\n        badge { min max }\n        paint { min max }\n        tooltip { min max }\n      }\n      tags { max maxLen }\n      rates { key count windowSeconds }\n      account { key default effective windowSeconds }\n    }\n  }\n": types.PublicLimitsDocument,
    "\n  mutation CreateRole($input: CreateRoleInput!) {\n    createRole(input: $input) {\n      ...RoleFields\n    }\n  }\n": types.CreateRoleDocument,
    "\n  mutation UpdateRole($id: String!, $input: UpdateRoleInput!) {\n    updateRole(id: $id, input: $input) {\n      ...RoleFields\n    }\n  }\n": types.UpdateRoleDocument,
    "\n  mutation SetRoleLocked($id: String!, $locked: Boolean!) {\n    setRoleLocked(id: $id, locked: $locked) {\n      ...RoleFields\n    }\n  }\n": types.SetRoleLockedDocument,
    "\n  mutation DeleteRole($id: String!) {\n    deleteRole(id: $id)\n  }\n": types.DeleteRoleDocument,
    "\n  query QuickSearch($query: String!, $includeDeleted: Boolean) {\n    quickSearch(query: $query, includeDeleted: $includeDeleted) {\n      emotes {\n        ...EmoteFields\n      }\n      users {\n        account {\n          id\n          displayName\n          avatar\n        }\n        identities {\n          platform\n          login\n          displayName\n        }\n      }\n    }\n  }\n": types.QuickSearchDocument,
    "\n  query EditableChannels {\n    myEditableChannels {\n      role\n      channel {\n        platform\n        login\n        account {\n          id\n          displayName\n          avatar\n        }\n      }\n      onlySets {\n        id\n        name\n      }\n    }\n  }\n": types.EditableChannelsDocument,
    "\n  fragment SeasonFields on Season {\n    id\n    key\n    name\n    defaultStart\n    defaultEnd\n    moving\n    retired\n    years {\n      year\n      startsOn\n      endsOn\n    }\n  }\n": types.SeasonFieldsFragmentDoc,
    "\n  fragment SeasonalLinkFields on SeasonalLink {\n    id\n    state\n    season {\n      ...SeasonFields\n    }\n    version {\n      ...EmoteFields\n    }\n    original {\n      ...EmoteFields\n    }\n    familyId\n    similarity\n    needsSecond\n    nearIdentical\n    source\n    creator {\n      id\n      displayName\n      avatar\n    }\n    firstReviewer {\n      id\n      displayName\n      avatar\n    }\n    firstReviewedAt\n    secondReviewer {\n      id\n      displayName\n      avatar\n    }\n    decidedBy {\n      id\n      displayName\n      avatar\n    }\n    decidedAt\n    reason\n    pulledAt\n    openReports\n    versionListed\n    fileChanged\n    served\n    createdAt\n    queuedAt\n  }\n": types.SeasonalLinkFieldsFragmentDoc,
    "\n  fragment EmoteFamilyFields on EmoteFamily {\n    id\n    members {\n      ...EmoteFields\n    }\n  }\n": types.EmoteFamilyFieldsFragmentDoc,
    "\n  query Seasons($includeRetired: Boolean! = false) {\n    seasons(includeRetired: $includeRetired) {\n      ...SeasonFields\n    }\n  }\n": types.SeasonsDocument,
    "\n  query EmoteSeasonal($id: String!) {\n    emoteSeasonal(id: $id) {\n      versions {\n        linkId\n        season {\n          ...SeasonFields\n        }\n        emote {\n          ...EmoteFields\n        }\n      }\n      versionOf {\n        linkId\n        season {\n          ...SeasonFields\n        }\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": types.EmoteSeasonalDocument,
    "\n  query SeasonalPermit {\n    seasonalPermit {\n      allowed\n      code\n      message\n      reviewer\n      allowedFrom\n    }\n  }\n": types.SeasonalPermitDocument,
    "\n  mutation SuggestSeasonalVersion($input: SuggestSeasonalInput!) {\n    suggestSeasonalVersion(input: $input) {\n      id\n      state\n    }\n  }\n": types.SuggestSeasonalVersionDocument,
    "\n  mutation ReportSeasonalLink($id: String!, $reason: String!) {\n    reportSeasonalLink(id: $id, reason: $reason)\n  }\n": types.ReportSeasonalLinkDocument,
    "\n  query SeasonalQueue($section: SeasonalQueueSection! = PENDING, $page: Int! = 1, $perPage: Int! = 50) {\n    seasonalQueue(section: $section, page: $page, perPage: $perPage) {\n      total\n      page\n      perPage\n      items {\n        ...SeasonalLinkFields\n      }\n    }\n  }\n": types.SeasonalQueueDocument,
    "\n  query SeasonalLink($id: String!) {\n    seasonalLink(id: $id) {\n      link {\n        ...SeasonalLinkFields\n      }\n      family {\n        ...EmoteFamilyFields\n      }\n      reports {\n        id\n        reporter {\n          id\n          displayName\n          avatar\n        }\n        reason\n        state\n        createdAt\n        resolvedAt\n      }\n      otherLinks {\n        ...SeasonalLinkFields\n      }\n    }\n  }\n": types.SeasonalLinkDocument,
    "\n  query SeasonalCounts {\n    seasonalCounts {\n      pending\n      secondApproval\n      reported\n    }\n  }\n": types.SeasonalCountsDocument,
    "\n  mutation ApproveSeasonalLink($id: String!) {\n    approveSeasonalLink(id: $id) {\n      ...SeasonalLinkFields\n    }\n  }\n": types.ApproveSeasonalLinkDocument,
    "\n  mutation RejectSeasonalLink($id: String!, $reason: String) {\n    rejectSeasonalLink(id: $id, reason: $reason) {\n      ...SeasonalLinkFields\n    }\n  }\n": types.RejectSeasonalLinkDocument,
    "\n  mutation UpdateSeasonalLink($id: String!, $input: SeasonalLinkChange!) {\n    updateSeasonalLink(id: $id, input: $input) {\n      ...SeasonalLinkFields\n    }\n  }\n": types.UpdateSeasonalLinkDocument,
    "\n  mutation KeepSeasonalLink($id: String!) {\n    keepSeasonalLink(id: $id) {\n      ...SeasonalLinkFields\n    }\n  }\n": types.KeepSeasonalLinkDocument,
    "\n  query EmoteFamily($emoteId: String!) {\n    emoteFamily(emoteId: $emoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n": types.EmoteFamilyDocument,
    "\n  query EmoteFamilySuggestions($emoteId: String!) {\n    emoteFamilySuggestions(emoteId: $emoteId) {\n      similarity\n      sameFile\n      emote {\n        ...EmoteFields\n      }\n    }\n  }\n": types.EmoteFamilySuggestionsDocument,
    "\n  mutation AddEmoteFamilyMember($emoteId: String!, $memberId: String!) {\n    addEmoteFamilyMember(emoteId: $emoteId, memberId: $memberId) {\n      ...EmoteFamilyFields\n    }\n  }\n": types.AddEmoteFamilyMemberDocument,
    "\n  mutation RemoveEmoteFamilyMember($emoteId: String!) {\n    removeEmoteFamilyMember(emoteId: $emoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n": types.RemoveEmoteFamilyMemberDocument,
    "\n  mutation MergeEmoteFamilies($intoEmoteId: String!, $fromEmoteId: String!) {\n    mergeEmoteFamilies(intoEmoteId: $intoEmoteId, fromEmoteId: $fromEmoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n": types.MergeEmoteFamiliesDocument,
    "\n  mutation CreateSeason($input: SeasonInput!) {\n    createSeason(input: $input) {\n      ...SeasonFields\n    }\n  }\n": types.CreateSeasonDocument,
    "\n  mutation UpdateSeason($id: String!, $input: SeasonUpdate!) {\n    updateSeason(id: $id, input: $input) {\n      ...SeasonFields\n    }\n  }\n": types.UpdateSeasonDocument,
    "\n  mutation SetSeasonYear($id: String!, $year: Int!, $startsOn: String!, $endsOn: String!) {\n    setSeasonYear(id: $id, year: $year, startsOn: $startsOn, endsOn: $endsOn) {\n      ...SeasonFields\n    }\n  }\n": types.SetSeasonYearDocument,
    "\n  mutation ClearSeasonYear($id: String!, $year: Int!) {\n    clearSeasonYear(id: $id, year: $year) {\n      ...SeasonFields\n    }\n  }\n": types.ClearSeasonYearDocument,
    "\n  mutation DeleteSeason($id: String!) {\n    deleteSeason(id: $id)\n  }\n": types.DeleteSeasonDocument,
    "\n  fragment SetFields on EmoteSet {\n    id\n    name\n    kind\n    isDefault\n    isExtra\n    visibility\n    capacity\n    slotsUsed\n    owner {\n      id\n      displayName\n      avatar\n    }\n  }\n": types.SetFieldsFragmentDoc,
    "\n  query MySets {\n    mySets {\n      ...SetFields\n    }\n    editorSets {\n      ...SetFields\n    }\n    editorOf {\n      account {\n        id\n        displayName\n      }\n      permissions\n    }\n  }\n": types.MySetsDocument,
    "\n  query MySetMembers {\n    mySets {\n      id\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n    editorSets {\n      id\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n": types.MySetMembersDocument,
    "\n  query SetEmotes($id: String!, $query: String, $page: Int, $perPage: Int) {\n    setEmotes(id: $id, query: $query, page: $page, perPage: $perPage) {\n      total\n      items {\n        name\n        zeroWidth\n        addedAt\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": types.SetEmotesDocument,
    "\n  query SetSlots($id: String!, $page: Int, $perPage: Int) {\n    set(id: $id) {\n      id\n      capacity\n      slotsUsed\n    }\n    setEmotes(id: $id, page: $page, perPage: $perPage) {\n      total\n      items {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n": types.SetSlotsDocument,
    "\n  mutation CreateSet($input: CreateSetInput!) {\n    createSet(input: $input) {\n      id\n    }\n  }\n": types.CreateSetDocument,
    "\n  mutation UpdateSet($id: String!, $input: UpdateSetInput!) {\n    updateSet(id: $id, input: $input) {\n      id\n      name\n      visibility\n      capacity\n      capacityOverride\n      tags\n    }\n  }\n": types.UpdateSetDocument,
    "\n  mutation DeleteSet($id: String!) {\n    deleteSet(id: $id)\n  }\n": types.DeleteSetDocument,
    "\n  query SetCapacityRange($id: String!) {\n    setCapacityRange(id: $id) {\n      min\n      max\n      ownerMax\n      used\n      staff\n      unlocked\n    }\n  }\n": types.SetCapacityRangeDocument,
    "\n  query SetMenu($id: String!) {\n    setCapacityRange(id: $id) {\n      min\n      max\n      ownerMax\n      used\n      staff\n      unlocked\n    }\n    editorOf {\n      account {\n        id\n      }\n      permissions\n      allSets\n      setIds\n    }\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n  }\n": types.SetMenuDocument,
    "\n  mutation AddSetEmote($setId: String!, $emoteId: String!, $input: AddSetEmoteInput) {\n    addSetEmote(setId: $setId, emoteId: $emoteId, input: $input) {\n      name\n    }\n  }\n": types.AddSetEmoteDocument,
    "\n  mutation UpdateSetEmote($setId: String!, $emoteId: String!, $name: String, $input: UpdateSetEmoteInput!) {\n    updateSetEmote(setId: $setId, emoteId: $emoteId, name: $name, input: $input) {\n      name\n      zeroWidth\n    }\n  }\n": types.UpdateSetEmoteDocument,
    "\n  mutation RemoveSetEmote($setId: String!, $emoteId: String!, $name: String) {\n    removeSetEmote(setId: $setId, emoteId: $emoteId, name: $name)\n  }\n": types.RemoveSetEmoteDocument,
    "\n  mutation RemoveSetEditor($setId: String!, $accountId: String!) {\n    removeSetEditor(setId: $setId, accountId: $accountId)\n  }\n": types.RemoveSetEditorDocument,
    "\n  query SetHistory($setId: String!) {\n    setHistory(setId: $setId) {\n      version\n      actions { actorId actorName action name nextName at }\n      snapshots { at total added removed unavailable }\n    }\n  }\n": types.SetHistoryDocument,
    "\n  mutation RestoreSetSnapshot($setId: String!, $at: String!, $expectedVersion: String!) {\n    restoreSetSnapshot(setId: $setId, at: $at, expectedVersion: $expectedVersion)\n  }\n": types.RestoreSetSnapshotDocument,
    "\n  fragment SetSchedulesFields on SetSchedules {\n    schedules {\n      id\n      setId\n      setName\n      kind\n      timeZone\n      startsAt\n      endsAt\n      days\n      startTime\n      endTime\n    }\n    activeSetId\n    activeSetName\n    runningId\n    returnSetId\n    next {\n      at\n      starts\n      setId\n      setName\n    }\n  }\n": types.SetSchedulesFieldsFragmentDoc,
    "\n  query ChannelSetSchedules($platform: Platform!, $id: String!) {\n    channelSetSchedules(platform: $platform, id: $id) {\n      ...SetSchedulesFields\n    }\n  }\n": types.ChannelSetSchedulesDocument,
    "\n  mutation AddSetSchedule($platform: Platform!, $id: String!, $input: SetScheduleInput!) {\n    addSetSchedule(platform: $platform, id: $id, input: $input) {\n      ...SetSchedulesFields\n    }\n  }\n": types.AddSetScheduleDocument,
    "\n  mutation RemoveSetSchedule($platform: Platform!, $id: String!, $scheduleId: String!) {\n    removeSetSchedule(platform: $platform, id: $id, scheduleId: $scheduleId) {\n      ...SetSchedulesFields\n    }\n  }\n": types.RemoveSetScheduleDocument,
    "\n  fragment SetThemesFields on SetThemes {\n    setId\n    themes {\n      id\n      name\n      season {\n        ...SeasonFields\n      }\n      automatic\n      timeZone\n      versions\n      runningUntil\n    }\n    activeId\n    endsWithSeason\n  }\n": types.SetThemesFieldsFragmentDoc,
    "\n  query SetThemes($setId: String!) {\n    setThemes(setId: $setId) {\n      ...SetThemesFields\n    }\n  }\n": types.SetThemesDocument,
    "\n  query SetThemeSlots($themeId: String!) {\n    setThemeSlots(themeId: $themeId) {\n      name\n      emote {\n        ...EmoteFields\n      }\n      version {\n        ...EmoteFields\n      }\n      suggestions {\n        ...EmoteFields\n      }\n    }\n  }\n": types.SetThemeSlotsDocument,
    "\n  mutation CreateSetTheme($setId: String!, $season: String, $name: String) {\n    createSetTheme(setId: $setId, season: $season, name: $name) {\n      ...SetThemesFields\n    }\n  }\n": types.CreateSetThemeDocument,
    "\n  mutation UpdateSetTheme($id: String!, $name: String, $automatic: Boolean, $timeZone: String) {\n    updateSetTheme(id: $id, name: $name, automatic: $automatic, timeZone: $timeZone) {\n      ...SetThemesFields\n    }\n  }\n": types.UpdateSetThemeDocument,
    "\n  mutation SwitchSetTheme($setId: String!, $themeId: String, $untilSeasonEnds: Boolean!) {\n    switchSetTheme(setId: $setId, themeId: $themeId, untilSeasonEnds: $untilSeasonEnds) {\n      ...SetThemesFields\n    }\n  }\n": types.SwitchSetThemeDocument,
    "\n  mutation PickSetThemeVersion($themeId: String!, $name: String!, $emoteId: String) {\n    pickSetThemeVersion(themeId: $themeId, name: $name, emoteId: $emoteId) {\n      ...SetThemesFields\n    }\n  }\n": types.PickSetThemeVersionDocument,
    "\n  mutation DeleteSetTheme($id: String!) {\n    deleteSetTheme(id: $id) {\n      ...SetThemesFields\n    }\n  }\n": types.DeleteSetThemeDocument,
    "\n  query PublicSet($id: String!, $emotesUpTo: Int) {\n    set(id: $id, emotesUpTo: $emotesUpTo) {\n      id\n      name\n      kind\n      isDefault\n      isExtra\n      visibility\n      capacity\n      capacityOverride\n      slotsUsed\n      tags\n      createdAt\n      version\n      owner {\n        id\n        displayName\n        avatar\n      }\n      emotes {\n        name\n        zeroWidth\n        addedAt\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n": types.PublicSetDocument,
    "\n  query SetChanges($id: String!, $since: Int!) {\n    setChanges(id: $id, since: $since) {\n      version\n      full\n      removedNames\n      added {\n        ...SetMemberFields\n      }\n      renamed {\n        ...SetMemberFields\n      }\n      updated {\n        ...SetMemberFields\n      }\n    }\n  }\n": types.SetChangesDocument,
    "\n  fragment SetMemberFields on SetEmote {\n    name\n    zeroWidth\n    addedAt\n    emote {\n      ...EmoteFields\n    }\n  }\n": types.SetMemberFieldsFragmentDoc,
    "\n  query SetEditors($id: String!) {\n    setEditors(setId: $id) {\n      id\n      displayName\n      avatar\n    }\n  }\n": types.SetEditorsDocument,
    "\n  query SetNameClashes($id: String!) {\n    setNameClashes(setId: $id) {\n      channel\n      checked\n      unavailable\n      note\n      clashes {\n        name\n        emote {\n          name\n          emote {\n            ...EmoteFields\n          }\n        }\n        sources {\n          provider\n          scope\n        }\n      }\n    }\n  }\n": types.SetNameClashesDocument,
    "\n  mutation CloneSet($id: String!, $name: String, $visibility: SetVisibility) {\n    cloneSet(id: $id, name: $name, visibility: $visibility) {\n      copied\n      skipped\n      set {\n        id\n        name\n      }\n    }\n  }\n": types.CloneSetDocument,
    "\n  fragment ShopItemFields on ShopItem {\n    id\n    name\n    description\n    priceCents\n    currency\n    polarProductId\n    badges {\n      ...BadgeFields\n    }\n    paints {\n      ...PaintFields\n    }\n    subscriptionDays\n    activeFrom\n    activeTo\n    stockLimit\n    stockLeft\n    visible\n    sortOrder\n    available\n    owned\n    deleted\n  }\n": types.ShopItemFieldsFragmentDoc,
    "\n  query ShopItems($all: Boolean) {\n    shopItems(all: $all) {\n      ...ShopItemFields\n    }\n  }\n": types.ShopItemsDocument,
    "\n  fragment ShopLayoutFields on ShopLayout {\n    version\n    rest\n    rows {\n      height\n      blocks {\n        width\n        columns\n        itemIds\n      }\n    }\n  }\n": types.ShopLayoutFieldsFragmentDoc,
    "\n  query ShopLayout($all: Boolean) {\n    shopLayout(all: $all) {\n      ...ShopLayoutFields\n    }\n  }\n": types.ShopLayoutDocument,
    "\n  mutation SaveShopLayout($input: ShopLayoutInput!) {\n    saveShopLayout(input: $input) {\n      ...ShopLayoutFields\n    }\n  }\n": types.SaveShopLayoutDocument,
    "\n  query ShopItem($id: String!) {\n    shopItem(id: $id) {\n      ...ShopItemFields\n    }\n  }\n": types.ShopItemDocument,
    "\n  fragment ShopBannerFields on ShopBanner {\n    text\n    linkUrl\n    tone\n    version\n    enabled\n    startsAt\n    endsAt\n  }\n": types.ShopBannerFieldsFragmentDoc,
    "\n  query ShopStatus {\n    shopStatus {\n      paused\n      banner {\n        ...ShopBannerFields\n      }\n    }\n  }\n": types.ShopStatusDocument,
    "\n  fragment ShopSettingsFields on ShopSettings {\n    paused\n    pausedAt\n    banner {\n      ...ShopBannerFields\n    }\n    bannerLive\n    updatedAt\n    updatedBy {\n      id\n      displayName\n    }\n  }\n": types.ShopSettingsFieldsFragmentDoc,
    "\n  query ShopSettings {\n    shopSettings {\n      ...ShopSettingsFields\n    }\n  }\n": types.ShopSettingsDocument,
    "\n  mutation SetShopPaused($paused: Boolean!) {\n    setShopPaused(paused: $paused) {\n      ...ShopSettingsFields\n    }\n  }\n": types.SetShopPausedDocument,
    "\n  mutation SetShopBanner($input: ShopBannerInput) {\n    setShopBanner(input: $input) {\n      ...ShopSettingsFields\n    }\n  }\n": types.SetShopBannerDocument,
    "\n  fragment OrderFields on Order {\n    id\n    buyer {\n      id\n      displayName\n      avatar\n    }\n    recipient {\n      id\n      displayName\n      avatar\n    }\n    gift\n    itemId\n    itemName\n    status\n    amountCents\n    currency\n    paidTotalCents\n    paidCurrency\n    refundReason\n    createdAt\n    paidAt\n    refundedAt\n    failedAt\n    cart\n    soldOut\n    lines {\n      id\n      itemId\n      itemName\n      amountCents\n      status\n      unfulfilledReason\n      refundReason\n      refundedAt\n      gift\n      recipient {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.OrderFieldsFragmentDoc,
    "\n  mutation StartCheckout($itemId: String!, $recipient: RecipientInput, $idempotencyKey: String) {\n    startCheckout(itemId: $itemId, recipient: $recipient, idempotencyKey: $idempotencyKey) {\n      order {\n        ...OrderFields\n      }\n      transactionId\n      checkoutUrl\n      environment\n      provider\n    }\n  }\n": types.StartCheckoutDocument,
    "\n  mutation StartCartCheckout($lines: [CartLineInput!]!, $idempotencyKey: String) {\n    startCartCheckout(lines: $lines, idempotencyKey: $idempotencyKey) {\n      order {\n        ...OrderFields\n      }\n      transactionId\n      checkoutUrl\n      environment\n      provider\n    }\n  }\n": types.StartCartCheckoutDocument,
    "\n  query CartGiftCheck($lines: [CartLineInput!]!) {\n    cartGiftCheck(lines: $lines) {\n      itemId\n      recipientId\n      canReceive\n      owned\n      recipient {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n": types.CartGiftCheckDocument,
    "\n  query Order($id: String!) {\n    order(id: $id) {\n      ...OrderFields\n    }\n  }\n": types.OrderDocument,
    "\n  query MyOrders($page: Int, $perPage: Int) {\n    myOrders(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...OrderFields\n      }\n    }\n  }\n": types.MyOrdersDocument,
    "\n  mutation RedeemCode($code: String!, $idempotencyKey: String) {\n    redeemCode(code: $code, idempotencyKey: $idempotencyKey) {\n      name\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      subscriptionDays\n      subscriptionEndsAt\n      checkout {\n        transactionId\n        checkoutUrl\n        environment\n        heldUntil\n        renews\n        provider\n        plan\n        freeUntil\n        replaces\n      }\n    }\n  }\n": types.RedeemCodeDocument,
    "\n  mutation CreateShopItem($input: ShopItemInput!) {\n    createShopItem(input: $input) {\n      ...ShopItemFields\n    }\n  }\n": types.CreateShopItemDocument,
    "\n  mutation UpdateShopItem($id: String!, $input: ShopItemInput!) {\n    updateShopItem(id: $id, input: $input) {\n      ...ShopItemFields\n    }\n  }\n": types.UpdateShopItemDocument,
    "\n  mutation DeleteShopItem($id: String!) {\n    deleteShopItem(id: $id)\n  }\n": types.DeleteShopItemDocument,
    "\n  mutation ArrangeShopItems($ids: [String!]!) {\n    arrangeShopItems(ids: $ids) {\n      ...ShopItemFields\n    }\n  }\n": types.ArrangeShopItemsDocument,
    "\n  query AdminOrders($status: OrderStatus, $accountId: String, $itemId: String, $page: Int, $perPage: Int) {\n    orders(status: $status, accountId: $accountId, itemId: $itemId, page: $page, perPage: $perPage) {\n      total\n      items {\n        ...OrderFields\n        provider\n        providerTransactionId\n        refundRejectedAt\n      }\n    }\n  }\n": types.AdminOrdersDocument,
    "\n  mutation RefundOrder($id: String!, $reason: String!) {\n    refundOrder(id: $id, reason: $reason) {\n      ...OrderFields\n      provider\n      providerTransactionId\n      refundRejectedAt\n    }\n  }\n": types.RefundOrderDocument,
    "\n  mutation RefundOrderLine($orderId: String!, $lineId: String!, $reason: String!) {\n    refundOrderLine(orderId: $orderId, lineId: $lineId, reason: $reason) {\n      ...OrderFields\n      provider\n      providerTransactionId\n      refundRejectedAt\n    }\n  }\n": types.RefundOrderLineDocument,
    "\n  fragment CodeBatchFields on CodeBatch {\n    id\n    name\n    prefix\n    itemId\n    itemName\n    badgeIds\n    paintIds\n    eventIds\n    codeCount\n    usesPerCode\n    redemptions\n    expiresAt\n    disabledAt\n    createdBy {\n      id\n      displayName\n    }\n    createdAt\n    custom\n    customCode\n    codeLength\n    maxUses\n    perAccountLimit\n    startsAt\n    note\n    subscriptionDays\n    skipCheckout\n    autoRenew\n    pending\n    disabledCodes\n    status\n  }\n": types.CodeBatchFieldsFragmentDoc,
    "\n  query CodeBatches($page: Int, $perPage: Int) {\n    codeBatches(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...CodeBatchFields\n      }\n    }\n  }\n": types.CodeBatchesDocument,
    "\n  mutation CreateCodeBatch($input: CodeBatchInput!) {\n    createCodeBatch(input: $input) {\n      batch {\n        ...CodeBatchFields\n      }\n      codes\n      revealable\n    }\n  }\n": types.CreateCodeBatchDocument,
    "\n  mutation DisableCodeBatch($id: String!) {\n    disableCodeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n": types.DisableCodeBatchDocument,
    "\n  mutation DeleteCodeBatch($id: String!) {\n    deleteCodeBatch(id: $id)\n  }\n": types.DeleteCodeBatchDocument,
    "\n  mutation EnableCodeBatch($id: String!) {\n    enableCodeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n": types.EnableCodeBatchDocument,
    "\n  query CodeBatch($id: String!) {\n    codeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n": types.CodeBatchDocument,
    "\n  query RedeemCodes($batchId: String!, $page: Int, $perPage: Int) {\n    redeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        hint\n        uses\n        pending\n        disabledAt\n        createdAt\n        revealable\n      }\n    }\n  }\n": types.RedeemCodesDocument,
    "\n  mutation RevealRedeemCodes($batchId: String!, $page: Int, $perPage: Int) {\n    revealRedeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        hint\n        code\n      }\n    }\n  }\n": types.RevealRedeemCodesDocument,
    "\n  mutation SetRedeemCodeDisabled($id: String!, $disabled: Boolean!) {\n    setRedeemCodeDisabled(id: $id, disabled: $disabled) {\n      id\n      hint\n      uses\n      pending\n      disabledAt\n      createdAt\n      revealable\n    }\n  }\n": types.SetRedeemCodeDisabledDocument,
    "\n  query CodeRedemptions($batchId: String!, $page: Int, $perPage: Int) {\n    codeRedemptions(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        codeId\n        codeHint\n        account {\n          id\n          displayName\n          avatar\n        }\n        status\n        redeemedAt\n        completedAt\n        heldUntil\n      }\n    }\n  }\n": types.CodeRedemptionsDocument,
    "\n  query ShopCounts($items: Boolean!, $orders: Boolean!, $codes: Boolean!) {\n    shopItems(all: true) @include(if: $items) {\n      id\n    }\n    orders(page: 1, perPage: 1) @include(if: $orders) {\n      total\n    }\n    codeBatches(page: 1, perPage: 1) @include(if: $codes) {\n      total\n    }\n  }\n": types.ShopCountsDocument,
    "\n  fragment SubscriptionFields on SubscriptionBilling {\n    available\n    state\n    paidUntil\n    renewsAt\n    canManage\n    trial\n  }\n": types.SubscriptionFieldsFragmentDoc,
    "\n  mutation SubscriptionPortal {\n    subscriptionPortal\n  }\n": types.SubscriptionPortalDocument,
    "\n  query AccountSubscriptionBilling($accountId: String!) {\n    accountSubscriptionBilling(accountId: $accountId) {\n      ...SubscriptionFields\n    }\n  }\n": types.AccountSubscriptionBillingDocument,
    "\n  fragment AnnouncementFields on Announcement {\n    id\n    kind\n    text\n    linkUrl\n    linkLabel\n    badgeId\n    types\n    title\n    details\n    startsAt\n    endsAt\n    endedAt\n    createdAt\n    updatedAt\n    live\n    emote {\n      id\n      name\n      host\n      animated\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n  }\n": types.AnnouncementFieldsFragmentDoc,
    "\n  query ActiveAnnouncement {\n    activeAnnouncement {\n      ...AnnouncementFields\n    }\n  }\n": types.ActiveAnnouncementDocument,
    "\n  query ActivePopups {\n    activePopups {\n      ...AnnouncementFields\n    }\n  }\n": types.ActivePopupsDocument,
    "\n  query Announcements {\n    announcements {\n      ...AnnouncementFields\n    }\n  }\n": types.AnnouncementsDocument,
    "\n  mutation CreateAnnouncement($input: AnnouncementInput!) {\n    createAnnouncement(input: $input) {\n      ...AnnouncementFields\n    }\n  }\n": types.CreateAnnouncementDocument,
    "\n  mutation UpdateAnnouncement($id: String!, $input: AnnouncementInput!) {\n    updateAnnouncement(id: $id, input: $input) {\n      ...AnnouncementFields\n    }\n  }\n": types.UpdateAnnouncementDocument,
    "\n  mutation EndAnnouncement($id: String!) {\n    endAnnouncement(id: $id) {\n      ...AnnouncementFields\n    }\n  }\n": types.EndAnnouncementDocument,
    "\n  query NotificationPrefs {\n    myNotificationPrefs {\n      kind\n      notify\n      toast\n      required\n    }\n  }\n": types.NotificationPrefsDocument,
    "\n  mutation SetNotificationPrefs($prefs: [NotificationPrefInput!]!) {\n    setNotificationPrefs(prefs: $prefs) {\n      kind\n      notify\n      toast\n      required\n    }\n  }\n": types.SetNotificationPrefsDocument,
    "\n  query SignInPlatforms {\n    signInPlatforms\n  }\n": types.SignInPlatformsDocument,
    "\n  fragment SentMessageFields on SentStaffMessage {\n    id\n    tone\n    types\n    title\n    text\n    showSender\n    sentBy {\n      id\n      displayName\n      avatar\n    }\n    createdAt\n    withdrawnAt\n    recipientCount\n    seenCount\n  }\n": types.SentMessageFieldsFragmentDoc,
    "\n  query StaffMessages($before: String, $accountId: String) {\n    staffMessages(before: $before, accountId: $accountId) {\n      ...SentMessageFields\n    }\n  }\n": types.StaffMessagesDocument,
    "\n  query StaffMessageRecipients($id: String!) {\n    staffMessageRecipients(id: $id) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      seenAt\n    }\n  }\n": types.StaffMessageRecipientsDocument,
    "\n  mutation SendStaffMessage($input: StaffMessageInput!) {\n    sendStaffMessage(input: $input) {\n      ...SentMessageFields\n    }\n  }\n": types.SendStaffMessageDocument,
    "\n  mutation WithdrawStaffMessage($id: String!) {\n    withdrawStaffMessage(id: $id)\n  }\n": types.WithdrawStaffMessageDocument,
    "\n  query MyStaffMessages {\n    myStaffMessages {\n      id\n      tone\n      title\n      text\n      senderName\n      open\n      createdAt\n    }\n  }\n": types.MyStaffMessagesDocument,
    "\n  mutation CloseStaffMessage($id: String!, $place: AnnouncementType!) {\n    closeStaffMessage(id: $id, place: $place)\n  }\n": types.CloseStaffMessageDocument,
    "\n  query PublicRestriction($accountId: String!) {\n    publicRestriction(accountId: $accountId) {\n      wholeAccount\n      temporary\n    }\n  }\n": types.PublicRestrictionDocument,
    "\n  query MyRestrictions {\n    myRestrictions {\n      kind\n      endsAt\n    }\n  }\n": types.MyRestrictionsDocument,
    "\n  query StaffNotes($accountId: String!) {\n    staffNotes(accountId: $accountId) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": types.StaffNotesDocument,
    "\n  mutation AddStaffNote($accountId: String!, $body: String!) {\n    addStaffNote(accountId: $accountId, body: $body) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n": types.AddStaffNoteDocument,
    "\n  mutation DeleteStaffNote($id: String!) {\n    deleteStaffNote(id: $id)\n  }\n": types.DeleteStaffNoteDocument,
    "\n  query AccountSessions($accountId: String!) {\n    accountSessions(accountId: $accountId) {\n      id\n      kind\n      device\n      createdAt\n      lastSeenAt\n      expiresAt\n    }\n  }\n": types.AccountSessionsDocument,
    "\n  fragment SubscriptionPaymentFields on SubscriptionPayment {\n    provider\n    polarOrderId\n    polarSubscriptionId\n    amountCents\n    currency\n    billingReason\n    granted\n    status\n    paidAt\n    refundRequestedAt\n    refundedAt\n  }\n": types.SubscriptionPaymentFieldsFragmentDoc,
    "\n  query AccountSubscriptionPayments($accountId: String!) {\n    accountSubscriptionPayments(accountId: $accountId) {\n      ...SubscriptionPaymentFields\n    }\n  }\n": types.AccountSubscriptionPaymentsDocument,
    "\n  mutation RefundSubscriptionPayment($polarOrderId: String!, $reason: String!) {\n    refundSubscriptionPayment(polarOrderId: $polarOrderId, reason: $reason) {\n      ...SubscriptionPaymentFields\n    }\n  }\n": types.RefundSubscriptionPaymentDocument,
    "\n  mutation GrantSubscription($accountId: String!, $days: Int!, $reason: String!) {\n    grantSubscription(accountId: $accountId, days: $days, reason: $reason) {\n      id\n      plan\n      state\n      startsAt\n      endsAt\n      source\n    }\n  }\n": types.GrantSubscriptionDocument,
    "\n  fragment StaffGiftFields on StaffGift {\n    id\n    provider\n    kind\n    anonymous\n    status\n    amountCents\n    currency\n    polarOrderId\n    checkoutId\n    createdAt\n    paidAt\n    refundRequestedAt\n    refundedAt\n    buyer {\n      ...GiftPartyFields\n    }\n    recipient {\n      ...GiftPartyFields\n    }\n  }\n": types.StaffGiftFieldsFragmentDoc,
    "\n  query AccountSubscriptionGifts($accountId: String!) {\n    accountSubscriptionGifts(accountId: $accountId) {\n      ...StaffGiftFields\n    }\n  }\n": types.AccountSubscriptionGiftsDocument,
    "\n  mutation RefundSubscriptionGift($giftId: String!, $reason: String!) {\n    refundSubscriptionGift(giftId: $giftId, reason: $reason) {\n      ...StaffGiftFields\n    }\n  }\n": types.RefundSubscriptionGiftDocument,
    "\n  query AccountSubscriptions($accountId: String!) {\n    accountSubscriptions(accountId: $accountId) {\n      id\n      plan\n      state\n      startsAt\n      endsAt\n      source\n    }\n  }\n": types.AccountSubscriptionsDocument,
    "\n  fragment GrantFields on EntitlementGrant {\n    kind\n    itemId\n    itemName\n    accountId\n    source\n    reason\n    grantedBy\n    grantedAt\n    orderId\n    orderName\n    orderStatus\n    codeBatchId\n    codeBatchName\n    rewardId\n    rewardMonths\n    months\n    revokedAt\n    revokedBy\n    revokeReason\n    active\n  }\n": types.GrantFieldsFragmentDoc,
    "\n  query EntitlementGraph($accountId: String!) {\n    entitlementGraph(accountId: $accountId) {\n      ...GrantFields\n    }\n  }\n": types.EntitlementGraphDocument,
    "\n  query EntitlementHolders($kind: GrantKind!, $id: String!) {\n    entitlementHolders(kind: $kind, id: $id) {\n      ...GrantFields\n    }\n  }\n": types.EntitlementHoldersDocument,
    "\n  query StandingSettings {\n    standingSettings {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n    standingSettingsDefaults {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n    }\n  }\n": types.StandingSettingsDocument,
    "\n  query StandingRules {\n    standingSettings {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n    }\n  }\n": types.StandingRulesDocument,
    "\n  mutation SetStandingSettings($input: StandingSettingsInput!) {\n    setStandingSettings(input: $input) {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n  }\n": types.SetStandingSettingsDocument,
    "\n  fragment StatDayFields on StatDay {\n    day\n    accountsNew\n    accountsTotal\n    linksTwitch\n    linksKick\n    linksDiscord\n    identitiesTwitch\n    identitiesKick\n    identitiesDiscord\n    activeAccounts\n    visitors\n    emotesUploaded\n    emotesImported\n    emotesApproved\n    emotesRejected\n    emotesLive\n    setAdds\n    setRemoves\n    slotsTotal\n    channelAdds\n    channelRemoves\n    channelsNew\n    channelsTotal\n    setsNew\n    setsTotal\n    reportsNew\n  }\n": types.StatDayFieldsFragmentDoc,
    "\n  query SiteStats($days: Int) {\n    siteStats(days: $days) {\n      rangeDays\n      from\n      to\n      updatedAt\n      activeSince\n      visitorsSince\n      days {\n        ...StatDayFields\n      }\n      previousDays {\n        ...StatDayFields\n      }\n      topEmotes {\n        channels\n        sets\n        emote {\n          id\n          name\n          host\n          animated\n          files {\n            name\n            format\n            scale\n            width\n            height\n            size\n            isStatic\n          }\n        }\n      }\n      mostAdded {\n        channelsAdded\n        channelsRemoved\n        emote {\n          id\n          name\n          host\n          animated\n          files {\n            name\n            format\n            scale\n            width\n            height\n            size\n            isStatic\n          }\n        }\n      }\n    }\n  }\n": types.SiteStatsDocument,
    "\n  query SiteMoneyStats($days: Int) {\n    siteMoneyStats(days: $days) {\n      rangeDays\n      from\n      to\n      days {\n        day\n        orders\n        subscriptionPayments\n        subscribers\n        subsNew\n        subsRenewed\n        subsEnded\n        trialsStarted\n        trialsConverted\n        gifts\n        revenue {\n          currency\n          cents\n        }\n      }\n      previousDays {\n        day\n        orders\n        subscriptionPayments\n        subscribers\n        subsNew\n        subsRenewed\n        subsEnded\n        trialsStarted\n        trialsConverted\n        gifts\n        revenue {\n          currency\n          cents\n        }\n      }\n    }\n  }\n": types.SiteMoneyStatsDocument,
    "\n  fragment InsightDayFields on InsightDay {\n    day\n    cohortSize\n    cohortLinked\n    cohortEmoted\n    cohortBack7\n    cohortBack30\n    queuePending\n    reviewMedianMinutes\n    reviewP90Minutes\n    uploadsFailed\n    apiKeys\n    apiKeysUsed\n    appSignIns\n    webhookDeliveries\n    webhookFailures\n    rateLimited\n    wsPeak\n    wsAverage\n    requests\n    serverErrors\n    latencyP95Ms\n    searches\n    searchesEmpty\n    channelsTwitch\n    channelsKick\n    activeChannelsTwitch\n    activeChannelsKick\n    channelsNewTwitch\n    channelsNewKick\n  }\n": types.InsightDayFieldsFragmentDoc,
    "\n  query SiteInsights($days: Int) {\n    siteInsights(days: $days) {\n      rangeDays\n      from\n      to\n      since\n      returnsSince\n      days {\n        ...InsightDayFields\n      }\n      previousDays {\n        ...InsightDayFields\n      }\n      zeroSearches {\n        query\n        count\n      }\n      badges {\n        id\n        name\n        shown\n        owned\n      }\n      paints {\n        id\n        name\n        shown\n        owned\n      }\n    }\n  }\n": types.SiteInsightsDocument,
    "\n  fragment SubscriberRewardFields on SubscriberReward {\n    id\n    minMonths\n    note\n    state\n    launchAt\n    launchedAt\n    endsAt\n    holders\n    waiting\n    createdAt\n    updatedAt\n    items {\n      kind\n      id\n      name\n      hiddenInHub\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n    }\n  }\n": types.SubscriberRewardFieldsFragmentDoc,
    "\n  fragment SubscriberRewardRunFields on SubscriberRewardRun {\n    id\n    trigger\n    state\n    rewardId\n    requestedBy {\n      id\n      displayName\n    }\n    launched\n    given\n    accounts\n    error\n    createdAt\n    startedAt\n    finishedAt\n  }\n": types.SubscriberRewardRunFieldsFragmentDoc,
    "\n  query SubscriberRewards {\n    subscriberRewards {\n      rewards {\n        ...SubscriberRewardFields\n      }\n      subscribers\n      waiting\n      nextRunAt\n      openRun {\n        ...SubscriberRewardRunFields\n      }\n      runs {\n        ...SubscriberRewardRunFields\n      }\n    }\n  }\n": types.SubscriberRewardsDocument,
    "\n  query SubscriberRewardPreview($minMonths: Int!, $items: [SubscriberRewardItemInput!]!) {\n    subscriberRewardPreview(minMonths: $minMonths, items: $items) {\n      accounts\n      cosmetics\n    }\n  }\n": types.SubscriberRewardPreviewDocument,
    "\n  query MySubscriberProgress {\n    mySubscriberProgress {\n      subscribed\n      months\n      steps\n      nextStep\n    }\n  }\n": types.MySubscriberProgressDocument,
    "\n  mutation CreateSubscriberReward($input: SubscriberRewardInput!) {\n    createSubscriberReward(input: $input) {\n      ...SubscriberRewardFields\n    }\n  }\n": types.CreateSubscriberRewardDocument,
    "\n  mutation UpdateSubscriberReward($id: String!, $input: SubscriberRewardInput!) {\n    updateSubscriberReward(id: $id, input: $input) {\n      ...SubscriberRewardFields\n    }\n  }\n": types.UpdateSubscriberRewardDocument,
    "\n  mutation DeleteSubscriberReward($id: String!) {\n    deleteSubscriberReward(id: $id)\n  }\n": types.DeleteSubscriberRewardDocument,
    "\n  mutation EndSubscriberReward($id: String!) {\n    endSubscriberReward(id: $id) {\n      ...SubscriberRewardFields\n    }\n  }\n": types.EndSubscriberRewardDocument,
    "\n  mutation SetSubscriberRewardItemHidden($rewardId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $hidden: Boolean!) {\n    setSubscriberRewardItemHidden(rewardId: $rewardId, kind: $kind, cosmeticId: $cosmeticId, hidden: $hidden) {\n      ...SubscriberRewardFields\n    }\n  }\n": types.SetSubscriberRewardItemHiddenDocument,
    "\n  mutation PushSubscriberReward($id: String!) {\n    pushSubscriberReward(id: $id) {\n      ...SubscriberRewardRunFields\n    }\n  }\n": types.PushSubscriberRewardDocument,
    "\n  mutation RunSubscriberRewards {\n    runSubscriberRewards {\n      ...SubscriberRewardRunFields\n    }\n  }\n": types.RunSubscriberRewardsDocument,
    "\n  fragment HubBillingFields on SubscriptionBilling {\n    available\n    state\n    plan\n    nextPlan\n    nextPlanAt\n    paidUntil\n    renewsAt\n    chargeMovedFrom\n    chargeMovingTo\n    nextChargeCents\n    nextChargeCurrency\n    canManage\n    canMove\n    moved\n    trial\n    offers {\n      plan\n      priceCents\n      currency\n    }\n    giftOffers {\n      kind\n      months\n      days\n      priceCents\n      currency\n    }\n  }\n": types.HubBillingFieldsFragmentDoc,
    "\n  fragment GiftPartyFields on GiftParty {\n    id\n    displayName\n    login\n    platform\n    avatar\n  }\n": types.GiftPartyFieldsFragmentDoc,
    "\n  query MySubscription {\n    mySubscription {\n      ...HubBillingFields\n    }\n  }\n": types.MySubscriptionDocument,
    "\n  mutation StartSubscriptionCheckout($plan: SubscriptionPlan!) {\n    startSubscriptionCheckout(plan: $plan) {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n": types.StartSubscriptionCheckoutDocument,
    "\n  mutation MoveSubscription {\n    moveSubscription {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n": types.MoveSubscriptionDocument,
    "\n  mutation CancelSubscription {\n    cancelSubscription {\n      ...HubBillingFields\n    }\n  }\n": types.CancelSubscriptionDocument,
    "\n  mutation ResumeSubscription {\n    resumeSubscription {\n      ...HubBillingFields\n    }\n  }\n": types.ResumeSubscriptionDocument,
    "\n  mutation ChangeSubscriptionPlan($plan: SubscriptionPlan!) {\n    changeSubscriptionPlan(plan: $plan) {\n      ...HubBillingFields\n    }\n  }\n": types.ChangeSubscriptionPlanDocument,
    "\n  mutation KeepSubscriptionPlan {\n    keepSubscriptionPlan {\n      ...HubBillingFields\n    }\n  }\n": types.KeepSubscriptionPlanDocument,
    "\n  fragment HubCosmeticFields on SubscriberRewardItem {\n    kind\n    id\n    name\n    badge {\n      ...BadgeFields\n    }\n    paint {\n      ...PaintFields\n    }\n  }\n": types.HubCosmeticFieldsFragmentDoc,
    "\n  query HubProgress {\n    mySubscriberProgress {\n      subscribed\n      months\n      steps\n      nextStep\n      totalDays\n      currentCosmetics {\n        ...HubCosmeticFields\n      }\n      reachedStep\n      reachedCosmetics {\n        ...HubCosmeticFields\n      }\n      nextCosmetics {\n        ...HubCosmeticFields\n      }\n      nextStepAt\n      reachedPending\n      nextRunAt\n      changesInSeconds\n    }\n  }\n": types.HubProgressDocument,
    "\n  query MyReceivedGifts($limit: Int) {\n    myReceivedGifts(limit: $limit) {\n      id\n      kind\n      anonymous\n      startsAt\n      endsAt\n      state\n      from {\n        ...GiftPartyFields\n      }\n    }\n  }\n": types.MyReceivedGiftsDocument,
    "\n  query MySentGifts($limit: Int) {\n    mySentGifts(limit: $limit) {\n      id\n      kind\n      anonymous\n      status\n      createdAt\n      paidAt\n      checkoutId\n      recipient {\n        ...GiftPartyFields\n      }\n    }\n  }\n": types.MySentGiftsDocument,
    "\n  mutation StartGiftCheckout($recipientId: String!, $kind: GiftKind!, $anonymous: Boolean!, $recipientPlatform: Platform, $recipientLogin: String) {\n    startGiftCheckout(recipientId: $recipientId, kind: $kind, anonymous: $anonymous, recipientPlatform: $recipientPlatform, recipientLogin: $recipientLogin) {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n": types.StartGiftCheckoutDocument,
    "\n  fragment PersonCountFields on PersonCount {\n    account {\n      id\n      displayName\n      avatar\n    }\n    identities {\n      platform\n      login\n      displayName\n    }\n    count\n  }\n": types.PersonCountFieldsFragmentDoc,
    "\n  query ActivityTopActors($accountId: String, $emoteId: String, $filter: ActivityFilter, $limit: Int) {\n    activityTopActors(accountId: $accountId, emoteId: $emoteId, filter: $filter, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": types.ActivityTopActorsDocument,
    "\n  query AuditTopPeople(\n    $by: AuditPersonRole\n    $targetKind: String\n    $targetId: String\n    $actorId: String\n    $action: String\n    $actions: [String!]\n    $since: String\n    $until: String\n    $limit: Int\n  ) {\n    auditTopPeople(\n      by: $by\n      targetKind: $targetKind\n      targetId: $targetId\n      actorId: $actorId\n      action: $action\n      actions: $actions\n      since: $since\n      until: $until\n      limit: $limit\n    ) {\n      ...PersonCountFields\n    }\n  }\n": types.AuditTopPeopleDocument,
    "\n  query OrderTopBuyers($status: OrderStatus, $itemId: String, $limit: Int) {\n    orderTopBuyers(status: $status, itemId: $itemId, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": types.OrderTopBuyersDocument,
    "\n  query ReviewTopUploaders($filter: ReviewQueueFilter, $limit: Int) {\n    reviewTopUploaders(filter: $filter, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": types.ReviewTopUploadersDocument,
    "\n  query EntitlementTopHolders($limit: Int) {\n    entitlementTopHolders(limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n": types.EntitlementTopHoldersDocument,
};

/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment StudioPaintFields on Paint {\n    id\n    name\n    kind\n    angle\n    repeat\n    shape\n    color\n    stops {\n      at\n      color\n    }\n    shadows {\n      x\n      y\n      radius\n      color\n    }\n    image {\n      id\n      host\n      ready\n      width\n      height\n      animated\n      files {\n        name\n        format\n        scale\n        width\n        height\n        isStatic\n      }\n    }\n    updatedAt\n  }\n"): typeof import('./graphql').StudioPaintFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StudioPaints {\n    cosmetics {\n      paints {\n        ...StudioPaintFields\n      }\n    }\n  }\n"): typeof import('./graphql').StudioPaintsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StudioCreatePaint($input: PaintInput!) {\n    createPaint(input: $input) {\n      ...StudioPaintFields\n    }\n  }\n"): typeof import('./graphql').StudioCreatePaintDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StudioUpdatePaint($id: String!, $input: PaintInput!) {\n    updatePaint(id: $id, input: $input) {\n      ...StudioPaintFields\n    }\n  }\n"): typeof import('./graphql').StudioUpdatePaintDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StudioCosmeticImage($id: String!) {\n    cosmeticImage(id: $id) {\n      id\n      host\n      ready\n      width\n      height\n      animated\n      files {\n        name\n        format\n        scale\n        width\n        height\n        isStatic\n      }\n    }\n  }\n"): typeof import('./graphql').StudioCosmeticImageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StudioHistory {\n    paintStudioHistory\n  }\n"): typeof import('./graphql').StudioHistoryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StudioSaveHistory($history: String!) {\n    savePaintStudioHistory(history: $history)\n  }\n"): typeof import('./graphql').StudioSaveHistoryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetDisplayPlatform($platform: Platform!) {\n    setDisplayPlatform(platform: $platform) {\n      id\n      displayPlatform\n    }\n  }\n"): typeof import('./graphql').SetDisplayPlatformDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SignOutEverywhere {\n    signOutEverywhere\n  }\n"): typeof import('./graphql').SignOutEverywhereDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation Unlink($platform: Platform!) {\n    unlinkIdentity(platform: $platform) {\n      id\n    }\n  }\n"): typeof import('./graphql').UnlinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyNotifications {\n    myNotifications {\n      id\n      kind\n      payload\n      createdAt\n      read\n    }\n  }\n"): typeof import('./graphql').MyNotificationsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query NoteEmotes($ids: [ID!]!) {\n    emotes(ids: $ids) {\n      id\n      host\n      animated\n      processing\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n  }\n"): typeof import('./graphql').NoteEmotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation MarkRead($ids: [String!]) {\n    markNotificationsRead(ids: $ids)\n  }\n"): typeof import('./graphql').MarkReadDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query UnreadCount {\n    unreadNotificationCount\n  }\n"): typeof import('./graphql').UnreadCountDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MySessions {\n    mySessions {\n      id\n      kind\n      device\n      createdAt\n      lastSeenAt\n      expiresAt\n      current\n    }\n  }\n"): typeof import('./graphql').MySessionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyConsoleToken {\n    myConsoleToken {\n      id\n      createdAt\n      expiresAt\n    }\n  }\n"): typeof import('./graphql').MyConsoleTokenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeSession($id: String!) {\n    revokeSession(id: $id)\n  }\n"): typeof import('./graphql').RevokeSessionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeOtherSessions {\n    revokeOtherSessions\n  }\n"): typeof import('./graphql').RevokeOtherSessionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ExportMyData {\n    exportMyData\n  }\n"): typeof import('./graphql').ExportMyDataDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteAccount($confirm: String!) {\n    deleteAccount(confirm: $confirm)\n  }\n"): typeof import('./graphql').DeleteAccountDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PendingDeletion {\n    pendingDeletion {\n      requestedAt\n      eraseAfter\n      displayName\n      avatar\n    }\n  }\n"): typeof import('./graphql').PendingDeletionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RestoreAccount {\n    restoreAccount\n  }\n"): typeof import('./graphql').RestoreAccountDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyRoles {\n    me {\n      id\n      roles {\n        id\n        name\n        public\n        invisible\n        color\n      }\n    }\n  }\n"): typeof import('./graphql').MyRolesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Me {\n    me {\n      id\n      createdAt\n      permissions\n      displayPlatform\n      importPromptSeen\n      subscribed\n      bugReportsBlocked\n      avatar\n      setSlots {\n        unlocked\n        max\n        step\n        next\n        nextAt\n      }\n      identities {\n        platform\n        platformUserId\n        login\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').MeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountActivity($accountId: String!, $before: String, $limit: Int, $filter: ActivityFilter) {\n    accountActivityPage(accountId: $accountId, before: $before, limit: $limit, filter: $filter) {\n      entries {\n        id\n        kind\n        actor {\n          id\n          displayName\n          avatar\n        }\n        editor {\n          id\n          displayName\n          avatar\n        }\n        set {\n          id\n          name\n        }\n        emote {\n          id\n          name\n          host\n          files {\n            name\n            width\n            height\n            isStatic\n          }\n        }\n        fromName\n        toName\n        badge {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        paint {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        font {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        createdAt\n      }\n      next\n    }\n  }\n"): typeof import('./graphql').AccountActivityDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteActivity($emoteId: String!, $before: String, $limit: Int, $actorId: String) {\n    emoteActivityPage(emoteId: $emoteId, before: $before, limit: $limit, actorId: $actorId) {\n      entries {\n        id\n        kind\n        actor {\n          id\n          displayName\n          avatar\n        }\n        set {\n          id\n          name\n        }\n        emote {\n          id\n          name\n          host\n          files {\n            name\n            width\n            height\n            isStatic\n          }\n        }\n        fromName\n        toName\n        badge {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        paint {\n          fromId\n          fromName\n          toId\n          toName\n        }\n        createdAt\n      }\n      next\n    }\n  }\n"): typeof import('./graphql').EmoteActivityDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AdminEventRow on EmoteEvent {\n    id\n    slug\n    title\n    description\n    state\n    claimFrom\n    claimUntil\n    claimRoleId\n    claimRoleName\n    claimOpen\n    holderCount\n    createdAt\n    updatedAt\n    set {\n      id\n      name\n      capacity\n      slotsUsed\n    }\n    banner {\n      ...CosmeticImageFields\n    }\n    badges {\n      id\n      name\n    }\n    paints {\n      id\n      name\n    }\n  }\n"): typeof import('./graphql').AdminEventRowFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AdminEventFields on EmoteEvent {\n    ...AdminEventRow\n    set {\n      emotes {\n        name\n        emote {\n          id\n          name\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').AdminEventFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AdminEvents($state: EventState) {\n    events(state: $state) {\n      ...AdminEventRow\n    }\n  }\n"): typeof import('./graphql').AdminEventsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AdminEvent($slug: String!) {\n    event(slug: $slug) {\n      ...AdminEventFields\n    }\n  }\n"): typeof import('./graphql').AdminEventDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateEvent($input: CreateEvent!) {\n    createEvent(input: $input) {\n      ...AdminEventFields\n    }\n  }\n"): typeof import('./graphql').CreateEventDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateEvent($id: String!, $input: UpdateEvent!) {\n    updateEvent(id: $id, input: $input) {\n      ...AdminEventFields\n    }\n  }\n"): typeof import('./graphql').UpdateEventDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteEvent($id: String!) {\n    deleteEvent(id: $id)\n  }\n"): typeof import('./graphql').DeleteEventDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation GrantEventSet($eventId: String!, $accountId: String!, $reason: String) {\n    grantEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)\n  }\n"): typeof import('./graphql').GrantEventSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation GrantEventSetList($eventId: String!, $input: EventListGrant!) {\n    grantEventSetList(eventId: $eventId, input: $input) {\n      granted\n      already\n      notFound\n      refused\n    }\n  }\n"): typeof import('./graphql').GrantEventSetListDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeEventSet($eventId: String!, $accountId: String!, $reason: String) {\n    revokeEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)\n  }\n"): typeof import('./graphql').RevokeEventSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeEventEverything($eventId: String!, $accountId: String!, $reason: String) {\n    revokeEventEverything(eventId: $eventId, accountId: $accountId, reason: $reason) {\n      set\n      badgeIds\n      paintIds\n    }\n  }\n"): typeof import('./graphql').RevokeEventEverythingDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EventHolders($eventId: String!, $search: String, $page: Int, $perPage: Int) {\n    eventHolders(eventId: $eventId, search: $search, page: $page, perPage: $perPage) {\n      total\n      items {\n        account {\n          id\n          displayName\n        }\n        source\n        reason\n        grantedBy {\n          id\n          displayName\n        }\n        grantedAt\n        badgeIds\n        paintIds\n      }\n    }\n  }\n"): typeof import('./graphql').EventHoldersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment EventGiftGoalFields on EventGiftGoal {\n    id\n    eventId\n    giftsNeeded\n    countsFrom\n    countsUntil\n    note\n    reached\n    createdAt\n    updatedAt\n    items {\n      kind\n      id\n      name\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n    }\n  }\n"): typeof import('./graphql').EventGiftGoalFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EventGiftGoals($eventId: String!) {\n    eventGiftGoals(eventId: $eventId) {\n      ...EventGiftGoalFields\n    }\n  }\n"): typeof import('./graphql').EventGiftGoalsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateEventGiftGoal($eventId: String!, $input: EventGiftGoalInput!) {\n    createEventGiftGoal(eventId: $eventId, input: $input) {\n      ...EventGiftGoalFields\n    }\n  }\n"): typeof import('./graphql').CreateEventGiftGoalDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateEventGiftGoal($id: String!, $input: EventGiftGoalInput!) {\n    updateEventGiftGoal(id: $id, input: $input) {\n      ...EventGiftGoalFields\n    }\n  }\n"): typeof import('./graphql').UpdateEventGiftGoalDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteEventGiftGoal($id: String!) {\n    deleteEventGiftGoal(id: $id)\n  }\n"): typeof import('./graphql').DeleteEventGiftGoalDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query User($platform: Platform!, $login: String!) {\n    channelByLogin(platform: $platform, login: $login) {\n      platform\n      platformChannelId\n      login\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').UserDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query UserDetails($accountId: String!, $status: Boolean!, $roles: Boolean!) {\n    accountStatus(accountId: $accountId) @include(if: $status) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n    accountRoles(accountId: $accountId) @include(if: $roles) {\n      ...RoleFields\n    }\n  }\n"): typeof import('./graphql').UserDetailsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountPermissions($accountId: String!) {\n    accountPermissions(accountId: $accountId) {\n      permission\n      granted\n      effect\n      roleId\n      roleName\n      owner\n    }\n  }\n"): typeof import('./graphql').AccountPermissionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AllRoles {\n    roles {\n      ...RoleFields\n    }\n  }\n"): typeof import('./graphql').AllRolesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PlaceRestriction($accountId: String!, $input: RestrictionInput!) {\n    placeRestriction(accountId: $accountId, input: $input) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n  }\n"): typeof import('./graphql').PlaceRestrictionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LiftRestriction($accountId: String!, $kind: RestrictionKind!, $reason: String) {\n    liftRestriction(accountId: $accountId, kind: $kind, reason: $reason) {\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n    }\n  }\n"): typeof import('./graphql').LiftRestrictionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountRestrictions($accountId: String!) {\n    accountRestrictions(accountId: $accountId) {\n      id\n      kind\n      reason\n      endsAt\n      createdBy\n      createdAt\n      liftedAt\n      liftedBy\n      active\n    }\n  }\n"): typeof import('./graphql').AccountRestrictionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AssignRole($accountId: String!, $roleId: String!) {\n    assignRole(accountId: $accountId, roleId: $roleId)\n  }\n"): typeof import('./graphql').AssignRoleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UnassignRole($accountId: String!, $roleId: String!) {\n    unassignRole(accountId: $accountId, roleId: $roleId)\n  }\n"): typeof import('./graphql').UnassignRoleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartAvifBackfill {\n    startAvifBackfill\n  }\n"): typeof import('./graphql').StartAvifBackfillDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Audit(\n    $targetKind: String\n    $targetId: String\n    $actorId: String\n    $action: String\n    $actions: [String!]\n    $since: String\n    $until: String\n    $before: String\n    $limit: Int\n  ) {\n    auditLog(\n      targetKind: $targetKind\n      targetId: $targetId\n      actorId: $actorId\n      action: $action\n      actions: $actions\n      since: $since\n      until: $until\n      before: $before\n      limit: $limit\n    ) {\n      id\n      actorId\n      action\n      targetKind\n      targetId\n      before\n      after\n      createdAt\n    }\n  }\n"): typeof import('./graphql').AuditDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AvatarFiles on CustomAvatar {\n    animated\n    animatedPreferred\n    staticUrl\n    animatedUrl\n    sizes {\n      size\n      staticUrl\n      animatedUrl\n    }\n  }\n"): typeof import('./graphql').AvatarFilesFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AvatarPictureFields on AvatarPicture {\n    id\n    state\n    error\n    animated\n    width\n    height\n    createdAt\n    files {\n      ...AvatarFiles\n    }\n  }\n"): typeof import('./graphql').AvatarPictureFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment MyAvatarsFields on MyAvatars {\n    subscribed\n    currentId\n    animated\n    fallbackPlatform\n    fallbackAvatar\n    blocked {\n      until\n    }\n    limits {\n      maxBytes\n      maxSide\n      maxFrames\n      maxDurationMs\n      history\n      uploadsPerHour\n    }\n    pictures {\n      ...AvatarPictureFields\n    }\n  }\n"): typeof import('./graphql').MyAvatarsFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyAvatars {\n    myAvatars {\n      ...MyAvatarsFields\n    }\n  }\n"): typeof import('./graphql').MyAvatarsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetAvatar($id: String) {\n    setAvatar(id: $id) {\n      ...MyAvatarsFields\n    }\n  }\n"): typeof import('./graphql').SetAvatarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetAvatarAnimated($animated: Boolean!) {\n    setAvatarAnimated(animated: $animated) {\n      ...MyAvatarsFields\n    }\n  }\n"): typeof import('./graphql').SetAvatarAnimatedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteAvatar($id: String!) {\n    deleteAvatar(id: $id) {\n      ...MyAvatarsFields\n    }\n  }\n"): typeof import('./graphql').DeleteAvatarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AdminAvatarFields on AdminAvatar {\n    shown\n    pictures\n    current {\n      ...AvatarPictureFields\n    }\n    restriction {\n      id\n      until\n      reason\n      createdAt\n      createdBy {\n        id\n        displayName\n      }\n    }\n  }\n"): typeof import('./graphql').AdminAvatarFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountAvatar($accountId: String!) {\n    accountAvatar(accountId: $accountId) {\n      ...AdminAvatarFields\n    }\n  }\n"): typeof import('./graphql').AccountAvatarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveAccountAvatar($accountId: String!, $reason: String!) {\n    removeAccountAvatar(accountId: $accountId, reason: $reason)\n  }\n"): typeof import('./graphql').RemoveAccountAvatarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RestrictAvatarUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {\n    restrictAvatarUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {\n      ...AdminAvatarFields\n    }\n  }\n"): typeof import('./graphql').RestrictAvatarUploadsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LiftAvatarRestriction($accountId: String!) {\n    liftAvatarRestriction(accountId: $accountId) {\n      ...AdminAvatarFields\n    }\n  }\n"): typeof import('./graphql').LiftAvatarRestrictionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BlockedPictures {\n    blockedPictures {\n      total\n      items {\n        sha256\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').BlockedPicturesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LiftPictureBlock($sha256: String!) {\n    liftPictureBlock(sha256: $sha256)\n  }\n"): typeof import('./graphql').LiftPictureBlockDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment BugReportFields on BugReport {\n    id\n    summary\n    details\n    page\n    client\n    status\n    priority\n    reporter {\n      id\n      displayName\n      avatar\n    }\n    assignee {\n      id\n      displayName\n      avatar\n    }\n    createdAt\n    updatedAt\n    doneAt\n  }\n"): typeof import('./graphql').BugReportFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ReportBug($input: BugReportInput!) {\n    reportBug(input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').ReportBugDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BugReports($page: Int!, $perPage: Int!, $filter: BugReportFilter) {\n    bugReports(page: $page, perPage: $perPage, filter: $filter) {\n      total\n      page\n      perPage\n      items {\n        ...BugReportFields\n      }\n    }\n  }\n"): typeof import('./graphql').BugReportsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BugReport($id: String!) {\n    bugReport(id: $id) {\n      ...BugReportFields\n    }\n  }\n"): typeof import('./graphql').BugReportDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BugReportCounts {\n    bugReportCounts {\n      open\n      inProgress\n      done\n      closed\n      mine\n    }\n  }\n"): typeof import('./graphql').BugReportCountsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BugAssignees {\n    bugAssignees {\n      id\n      displayName\n      avatar\n    }\n  }\n"): typeof import('./graphql').BugAssigneesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateBugReport($id: String!, $input: BugReportUpdate!) {\n    updateBugReport(id: $id, input: $input) {\n      ...BugReportFields\n    }\n  }\n"): typeof import('./graphql').UpdateBugReportDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment CampaignFields on Campaign {\n    id\n    name\n    title\n    body\n    trigger\n    reward\n    trialDays\n    autoRenew\n    repeat\n    enabled\n    startsAt\n    endsAt\n    note\n    active\n    triggered\n    started\n    claimed\n    createdAt\n    updatedAt\n  }\n"): typeof import('./graphql').CampaignFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Campaigns {\n    campaigns {\n      ...CampaignFields\n    }\n  }\n"): typeof import('./graphql').CampaignsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateCampaign($input: CampaignInput!) {\n    createCampaign(input: $input) {\n      ...CampaignFields\n    }\n  }\n"): typeof import('./graphql').CreateCampaignDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateCampaign($id: String!, $input: CampaignInput!) {\n    updateCampaign(id: $id, input: $input) {\n      ...CampaignFields\n    }\n  }\n"): typeof import('./graphql').UpdateCampaignDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteCampaign($id: String!) {\n    deleteCampaign(id: $id)\n  }\n"): typeof import('./graphql').DeleteCampaignDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment CampaignOfferFields on CampaignOffer {\n    campaignId\n    title\n    body\n    trigger\n    reward\n    trialDays\n    autoRenew\n    endsAt\n    state\n    dismissed\n    reason\n    claimedAt\n    trialStartsAt\n    moves\n    firstPaymentAt\n  }\n"): typeof import('./graphql').CampaignOfferFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyCampaignOffers {\n    myCampaignOffers {\n      ...CampaignOfferFields\n    }\n  }\n"): typeof import('./graphql').MyCampaignOffersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ClaimCampaignOffer($campaignId: String!) {\n    claimCampaignOffer(campaignId: $campaignId) {\n      offer {\n        ...CampaignOfferFields\n      }\n      checkout {\n        transactionId\n        checkoutUrl\n        provider\n      }\n    }\n  }\n"): typeof import('./graphql').ClaimCampaignOfferDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DismissCampaignOffer($campaignId: String!) {\n    dismissCampaignOffer(campaignId: $campaignId)\n  }\n"): typeof import('./graphql').DismissCampaignOfferDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment CampaignRuleFields on CampaignRule {\n    id\n    name\n    event\n    enabled\n    oncePerAccount\n    startsAt\n    endsAt\n    givesCampaignId\n    givesTrigger\n    json\n    fired\n    lastFiredAt\n    createdAt\n    updatedAt\n  }\n"): typeof import('./graphql').CampaignRuleFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CampaignRules {\n    campaignRules {\n      ...CampaignRuleFields\n    }\n  }\n"): typeof import('./graphql').CampaignRulesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CampaignRuleCatalog {\n    campaignRuleCatalog {\n      version\n      events {\n        name\n        description\n        template\n        fields {\n          name\n          kind\n          description\n          ops\n          values\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').CampaignRuleCatalogDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ValidateCampaignRule($json: String!) {\n    validateCampaignRule(json: $json) {\n      ok\n      problems {\n        path\n        message\n      }\n      json\n      notes\n    }\n  }\n"): typeof import('./graphql').ValidateCampaignRuleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ImportCampaignRule($json: String!) {\n    importCampaignRule(json: $json) {\n      ...CampaignRuleFields\n    }\n  }\n"): typeof import('./graphql').ImportCampaignRuleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetCampaignRuleEnabled($id: String!, $enabled: Boolean!) {\n    setCampaignRuleEnabled(id: $id, enabled: $enabled) {\n      ...CampaignRuleFields\n    }\n  }\n"): typeof import('./graphql').SetCampaignRuleEnabledDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteCampaignRule($id: String!) {\n    deleteCampaignRule(id: $id)\n  }\n"): typeof import('./graphql').DeleteCampaignRuleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Channel($platform: Platform!, $login: String!) {\n    channelByLogin(platform: $platform, login: $login) {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').ChannelDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ChannelActivatableSets($platform: Platform!, $id: String!) {\n    channelActivatableSets(platform: $platform, id: $id) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      sets {\n        id\n        name\n        visibility\n        capacity\n        slotsUsed\n      }\n    }\n  }\n"): typeof import('./graphql').ChannelActivatableSetsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment CosmeticImageFields on CosmeticImage {\n    id\n    kind\n    host\n    animated\n    ready\n    width\n    height\n    files {\n      name\n      width\n      height\n      isStatic\n    }\n  }\n"): typeof import('./graphql').CosmeticImageFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment BadgeFields on Badge {\n    id\n    name\n    tooltip\n    requiresSubscription\n    createdAt\n    image {\n      ...CosmeticImageFields\n    }\n  }\n"): typeof import('./graphql').BadgeFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment PaintFields on Paint {\n    id\n    name\n    kind\n    requiresSubscription\n    createdAt\n    angle\n    repeat\n    shape\n    color\n    stops {\n      at\n      color\n    }\n    shadows {\n      x\n      y\n      radius\n      color\n    }\n    image {\n      ...CosmeticImageFields\n    }\n  }\n"): typeof import('./graphql').PaintFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Cosmetics {\n    cosmetics {\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      fonts {\n        id\n        name\n        url\n      }\n    }\n  }\n"): typeof import('./graphql').CosmeticsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query UserCosmetics($platform: Platform!, $userIds: [String!]!) {\n    userCosmetics(platform: $platform, userIds: $userIds) {\n      platformUserId\n      badgeId\n      paintId\n      fontId\n    }\n  }\n"): typeof import('./graphql').UserCosmeticsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountCosmetics($accountIds: [String!]!) {\n    accountCosmetics(accountIds: $accountIds, withNameColor: true) {\n      accountId\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n      fontId\n      nameColor\n    }\n  }\n"): typeof import('./graphql').AccountCosmeticsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountProfile($accountId: String!) {\n    accountProfile(accountId: $accountId) {\n      account {\n        id\n        displayName\n        avatar\n        avatarCustom {\n          animated\n        }\n      }\n      identities {\n        platform\n        login\n        displayName\n        platformUserId\n      }\n      roles {\n        id\n        name\n        color\n      }\n      roleColor\n      activeSets {\n        platform\n        login\n        setId\n        setName\n      }\n      editors {\n        id\n        displayName\n        avatar\n      }\n      createdAt\n    }\n  }\n"): typeof import('./graphql').AccountProfileDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CosmeticCollection($accountId: String!) {\n    cosmeticCollection(accountId: $accountId) {\n      accountId\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n    }\n  }\n"): typeof import('./graphql').CosmeticCollectionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyCosmetics($accountId: String) {\n    myCosmetics(accountId: $accountId) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      badgeId\n      paintId\n      fontId\n      canUseFonts\n      subscribed\n      subscriptionEndsAt\n      lockedBadgeIds\n      lockedPaintIds\n      rewardBadgeIds\n      rewardPaintIds\n    }\n  }\n"): typeof import('./graphql').MyCosmeticsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SelectBadge($badgeId: String, $ownerId: String) {\n    selectCosmetics(badgeId: $badgeId, ownerId: $ownerId) {\n      badgeId\n      paintId\n    }\n  }\n"): typeof import('./graphql').SelectBadgeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SelectPaint($paintId: String, $ownerId: String) {\n    selectCosmetics(paintId: $paintId, ownerId: $ownerId) {\n      badgeId\n      paintId\n    }\n  }\n"): typeof import('./graphql').SelectPaintDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SelectFont($fontId: String, $ownerId: String) {\n    selectCosmetics(fontId: $fontId, ownerId: $ownerId) {\n      fontId\n    }\n  }\n"): typeof import('./graphql').SelectFontDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CosmeticImage($id: String!) {\n    cosmeticImage(id: $id) {\n      ...CosmeticImageFields\n    }\n  }\n"): typeof import('./graphql').CosmeticImageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CosmeticCounts {\n    cosmeticCounts {\n      badges {\n        id\n        owners\n      }\n      paints {\n        id\n        owners\n      }\n    }\n  }\n"): typeof import('./graphql').CosmeticCountsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Entitlements($kind: CosmeticKind!, $accountId: String, $cosmeticId: String, $page: Int, $perPage: Int) {\n    cosmeticEntitlements(kind: $kind, accountId: $accountId, cosmeticId: $cosmeticId, page: $page, perPage: $perPage) {\n      total\n      items {\n        account {\n          id\n          displayName\n          avatar\n        }\n        kind\n        cosmeticId\n        source\n        reason\n        grantedBy {\n          id\n          displayName\n        }\n        grantedAt\n      }\n    }\n  }\n"): typeof import('./graphql').EntitlementsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateBadge($input: CreateBadgeInput!) {\n    createBadge(input: $input) {\n      ...BadgeFields\n    }\n  }\n"): typeof import('./graphql').CreateBadgeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateBadge($id: String!, $input: UpdateBadgeInput!) {\n    updateBadge(id: $id, input: $input) {\n      ...BadgeFields\n    }\n  }\n"): typeof import('./graphql').UpdateBadgeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BadgeSiteNames {\n    badgeSiteNames {\n      badgeId\n      siteName\n    }\n  }\n"): typeof import('./graphql').BadgeSiteNamesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetBadgeSiteName($badgeId: String!, $siteName: String) {\n    setBadgeSiteName(badgeId: $badgeId, siteName: $siteName) {\n      badgeId\n      siteName\n    }\n  }\n"): typeof import('./graphql').SetBadgeSiteNameDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemakeCosmeticImage($id: String!) {\n    remakeCosmeticImage(id: $id) {\n      ...CosmeticImageFields\n    }\n  }\n"): typeof import('./graphql').RemakeCosmeticImageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteBadge($id: String!) {\n    deleteBadge(id: $id)\n  }\n"): typeof import('./graphql').DeleteBadgeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetCosmeticRequiresSubscription($kind: CosmeticKind!, $id: String!, $required: Boolean!) {\n    setCosmeticRequiresSubscription(kind: $kind, id: $id, required: $required)\n  }\n"): typeof import('./graphql').SetCosmeticRequiresSubscriptionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeletePaint($id: String!) {\n    deletePaint(id: $id)\n  }\n"): typeof import('./graphql').DeletePaintDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation GrantCosmetic($input: GrantCosmeticInput!) {\n    grantCosmetic(input: $input) {\n      cosmeticId\n    }\n  }\n"): typeof import('./graphql').GrantCosmeticDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeCosmetic($accountId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $reason: String) {\n    revokeCosmetic(accountId: $accountId, kind: $kind, cosmeticId: $cosmeticId, reason: $reason)\n  }\n"): typeof import('./graphql').RevokeCosmeticDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountAllCosmetics($accountId: String!) {\n    accountAllCosmetics(accountId: $accountId) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n"): typeof import('./graphql').AccountAllCosmeticsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetAllCosmetics($accountId: String!, $enabled: Boolean!) {\n    setAllCosmetics(accountId: $accountId, enabled: $enabled) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n"): typeof import('./graphql').SetAllCosmeticsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment DeckCosmeticsFields on DeckCosmetics {\n    available\n    twitchId\n    picked\n    shown\n    badges {\n      id\n      title\n      number\n      animated\n      images {\n        size\n        url\n      }\n      animatedImages {\n        size\n        url\n      }\n    }\n    plus {\n      active\n      status\n      shown\n      live {\n        size\n        url\n      }\n    }\n  }\n"): typeof import('./graphql').DeckCosmeticsFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyDeckCosmetics($twitchId: String) {\n    myDeckCosmetics(twitchId: $twitchId) {\n      ...DeckCosmeticsFields\n    }\n  }\n"): typeof import('./graphql').MyDeckCosmeticsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PickDeckBadge($twitchId: String!, $badge: String) {\n    pickDeckBadge(twitchId: $twitchId, badge: $badge) {\n      ...DeckCosmeticsFields\n    }\n  }\n"): typeof import('./graphql').PickDeckBadgeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment StaffDeveloperAppFields on StaffDeveloperApp {\n    id\n    clientId\n    name\n    description\n    homepage\n    owner {\n      id\n      displayName\n      avatar\n    }\n    status\n    scopes\n    blockedScopes\n    deviceSignIn\n    redirectPath\n    redirectUris\n    createdAt\n    updatedAt\n    lastUsedAt\n    users\n    revokedAt\n    revokedReason\n    revokedBy {\n      id\n      displayName\n    }\n  }\n"): typeof import('./graphql').StaffDeveloperAppFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query DeveloperApps($page: Int!, $perPage: Int!, $filter: DeveloperAppFilter, $sort: DeveloperAppSort!) {\n    developerApps(page: $page, perPage: $perPage, filter: $filter, sort: $sort) {\n      items {\n        ...StaffDeveloperAppFields\n      }\n      total\n      page\n      perPage\n    }\n  }\n"): typeof import('./graphql').DeveloperAppsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query DeveloperApp($id: String!) {\n    developerApp(id: $id) {\n      ...StaffDeveloperAppFields\n    }\n  }\n"): typeof import('./graphql').DeveloperAppDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query DeveloperAppStats($id: String!, $days: Int!) {\n    developerAppStats(id: $id, days: $days) {\n      users\n      sessions\n      activeWeek\n      activeMonth\n      countedFrom\n      days {\n        day\n        requests\n        signIns\n        refused\n      }\n      scopes {\n        scope\n        users\n        uses\n      }\n    }\n  }\n"): typeof import('./graphql').DeveloperAppStatsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeDeveloperApp($id: String!, $reason: String) {\n    revokeDeveloperApp(id: $id, reason: $reason) {\n      ...StaffDeveloperAppFields\n    }\n  }\n"): typeof import('./graphql').RevokeDeveloperAppDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RestoreDeveloperApp($id: String!) {\n    restoreDeveloperApp(id: $id) {\n      ...StaffDeveloperAppFields\n    }\n  }\n"): typeof import('./graphql').RestoreDeveloperAppDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetDeveloperAppScopes($id: String!, $scopes: [String!]!) {\n    setDeveloperAppScopes(id: $id, scopes: $scopes) {\n      ...StaffDeveloperAppFields\n    }\n  }\n"): typeof import('./graphql').SetDeveloperAppScopesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyApiKeys {\n    myApiKeys {\n      id\n      name\n      prefix\n      createdAt\n      lastUsedAt\n      usage {\n        day\n        requests\n      }\n    }\n  }\n"): typeof import('./graphql').MyApiKeysDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateApiKey($name: String!) {\n    createApiKey(name: $name) {\n      key\n      apiKey {\n        id\n        name\n        prefix\n        createdAt\n        lastUsedAt\n        usage {\n          day\n          requests\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').CreateApiKeyDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeApiKey($id: String!) {\n    revokeApiKey(id: $id)\n  }\n"): typeof import('./graphql').RevokeApiKeyDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment DeveloperAppFields on DeveloperApp {\n    id\n    clientId\n    name\n    description\n    homepage\n    scopes\n    deviceSignIn\n    redirectPath\n    redirectUris\n    createdAt\n    updatedAt\n    revokedAt\n    revokedReason\n    blockedScopes\n  }\n"): typeof import('./graphql').DeveloperAppFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyApps {\n    myApps {\n      ...DeveloperAppFields\n    }\n  }\n"): typeof import('./graphql').MyAppsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateApp($input: DeveloperAppInput!) {\n    createApp(input: $input) {\n      ...DeveloperAppFields\n    }\n  }\n"): typeof import('./graphql').CreateAppDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateApp($id: String!, $input: DeveloperAppInput!) {\n    updateApp(id: $id, input: $input) {\n      ...DeveloperAppFields\n    }\n  }\n"): typeof import('./graphql').UpdateAppDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteApp($id: String!) {\n    deleteApp(id: $id)\n  }\n"): typeof import('./graphql').DeleteAppDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment WebhookFields on Webhook {\n    id\n    url\n    events\n    enabled\n    disabledReason\n    failedDeliveries\n    createdAt\n  }\n"): typeof import('./graphql').WebhookFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ChannelWebhooks($platform: Platform!, $id: String!) {\n    channelWebhooks(platform: $platform, id: $id) {\n      ...WebhookFields\n    }\n  }\n"): typeof import('./graphql').ChannelWebhooksDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateWebhook($platform: Platform!, $id: String!, $input: CreateWebhookInput!) {\n    createWebhook(platform: $platform, id: $id, input: $input) {\n      secret\n      webhook {\n        ...WebhookFields\n      }\n    }\n  }\n"): typeof import('./graphql').CreateWebhookDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateWebhook($id: String!, $input: UpdateWebhookInput!) {\n    updateWebhook(id: $id, input: $input) {\n      ...WebhookFields\n    }\n  }\n"): typeof import('./graphql').UpdateWebhookDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteWebhook($id: String!) {\n    deleteWebhook(id: $id)\n  }\n"): typeof import('./graphql').DeleteWebhookDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RotateWebhookSecret($id: String!) {\n    rotateWebhookSecret(id: $id) {\n      secret\n      webhook {\n        ...WebhookFields\n      }\n    }\n  }\n"): typeof import('./graphql').RotateWebhookSecretDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation TestWebhook($id: String!) {\n    testWebhook(id: $id) {\n      id\n      state\n    }\n  }\n"): typeof import('./graphql').TestWebhookDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query WebhookDeliveries($id: String!) {\n    webhookDeliveries(id: $id) {\n      id\n      eventType\n      eventId\n      state\n      attempts\n      responseStatus\n      error\n      durationMs\n      createdAt\n      finishedAt\n    }\n  }\n"): typeof import('./graphql').WebhookDeliveriesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AccountEditorFields on AccountEditor {\n    account {\n      id\n      displayName\n      avatar\n    }\n    permissions\n    allSets\n    setIds\n    grantedBy {\n      id\n      displayName\n    }\n    grantedAt\n  }\n"): typeof import('./graphql').AccountEditorFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Editors {\n    accountEditors {\n      ...AccountEditorFields\n    }\n    editorOf {\n      account {\n        id\n        displayName\n        avatar\n      }\n      permissions\n      allSets\n      setIds\n      grantedAt\n    }\n    mySets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n  }\n"): typeof import('./graphql').EditorsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddAccountEditor($input: AddAccountEditorInput!) {\n    addAccountEditor(input: $input) {\n      ...AccountEditorFields\n    }\n  }\n"): typeof import('./graphql').AddAccountEditorDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateAccountEditor($ownerId: String, $accountId: String!, $permissions: [EditorPermission!]!, $setIds: [String!]) {\n    updateAccountEditor(ownerId: $ownerId, accountId: $accountId, permissions: $permissions, setIds: $setIds) {\n      ...AccountEditorFields\n    }\n  }\n"): typeof import('./graphql').UpdateAccountEditorDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveAccountEditor($ownerId: String, $accountId: String!) {\n    removeAccountEditor(ownerId: $ownerId, accountId: $accountId)\n  }\n"): typeof import('./graphql').RemoveAccountEditorDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ReportEmote($id: String!, $reason: String!) {\n    reportEmote(id: $id, reason: $reason) {\n      id\n    }\n  }\n"): typeof import('./graphql').ReportEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MySetNames {\n    mySets {\n      id\n      name\n      kind\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').MySetNamesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SearchByOwner($owner: String!, $page: Int, $perPage: Int, $sort: EmoteSort, $after: String) {\n    searchEmotes(query: \"\", owner: $owner, page: $page, perPage: $perPage, sort: $sort, after: $after) {\n      total\n      page\n      perPage\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n"): typeof import('./graphql').SearchByOwnerDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AdminAccount($accountId: String!) {\n    adminAccount(accountId: $accountId) {\n      id\n      displayName\n      avatar\n      createdAt\n      uploadsBlocked\n      ticketsBlocked\n      bugReportsBlocked\n      blocked\n      uploadsBlockedUntil\n      ticketsBlockedUntil\n      bugReportsBlockedUntil\n      blockedUntil\n      identities {\n        platform\n        platformUserId\n        login\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').AdminAccountDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation TransferEmote($id: String!, $toAccountId: String!) {\n    transferEmote(id: $id, toAccountId: $toAccountId) {\n      ...EmoteFields\n    }\n  }\n"): typeof import('./graphql').TransferEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountEmotes($accountId: String!, $page: Int, $perPage: Int, $after: String) {\n    accountEmotes(accountId: $accountId, page: $page, perPage: $perPage, after: $after) {\n      total\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n"): typeof import('./graphql').AccountEmotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountReports($accountId: String!) {\n    accountReports(accountId: $accountId) {\n      about {\n        ...ReportFields\n      }\n      by {\n        ...ReportFields\n      }\n    }\n  }\n"): typeof import('./graphql').AccountReportsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PublicAccount($id: String!) {\n    account(id: $id) {\n      id\n      displayName\n      avatar\n    }\n  }\n"): typeof import('./graphql').PublicAccountDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteChannels($id: String!, $limit: Int, $offset: Int) {\n    emoteChannels(id: $id, limit: $limit, offset: $offset) {\n      platform\n      login\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteChannelsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RestoreEmote($id: String!) {\n    restoreEmote(id: $id) {\n      id\n      name\n    }\n  }\n"): typeof import('./graphql').RestoreEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteChannelUses($id: String!, $limit: Int, $offset: Int) {\n    emoteChannelUses(id: $id, limit: $limit, offset: $offset, perAccount: true) {\n      setId\n      setName\n      alias\n      aliases\n      addedAt\n      channel {\n        platform\n        login\n        account {\n          id\n          displayName\n          avatar\n        }\n      }\n      others {\n        setId\n        setName\n        alias\n        aliases\n        channel {\n          platform\n          login\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteChannelUsesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteLifecycle($emoteId: String!, $before: String, $limit: Int) {\n    emoteLifecycle(emoteId: $emoteId, before: $before, limit: $limit) {\n      next\n      entries {\n        id\n        kind\n        at\n        detail\n        previous\n        actor {\n          id\n          displayName\n          avatar\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteLifecycleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation EmoteReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {\n    reviewApprovals(ids: $ids, input: $input, seen: $seen, idempotencyKey: $idempotencyKey) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteReviewApprovalsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RequestEmoteListing($id: String!) {\n    requestEmoteListing(id: $id) {\n      ...EmoteFields\n    }\n  }\n"): typeof import('./graphql').RequestEmoteListingDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteMergePreview($id: String!, $intoId: String!) {\n    emoteMergePreview(id: $id, intoId: $intoId) {\n      source {\n        ...EmoteFields\n      }\n      target {\n        ...EmoteFields\n      }\n      followed\n      moves\n      collapses {\n        setId\n        setName\n        keptName\n        droppedName\n      }\n      dropped\n    }\n  }\n"): typeof import('./graphql').EmoteMergePreviewDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation MergeEmote($id: String!, $intoId: String!) {\n    mergeEmote(id: $id, intoId: $intoId) {\n      sourceId\n      target {\n        ...EmoteFields\n      }\n      moved\n      collapsed {\n        setId\n        setName\n        keptName\n        droppedName\n      }\n      dropped\n    }\n  }\n"): typeof import('./graphql').MergeEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteSlotRules {\n    emoteSlotSettings {\n      base\n      step\n      max\n    }\n  }\n"): typeof import('./graphql').EmoteSlotRulesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteSlotSettings {\n    emoteSlotSettings {\n      base\n      step\n      max\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteSlotSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteSlotPreview($input: EmoteSlotSettingsInput!) {\n    emoteSlotPreview(input: $input) {\n      accounts\n      sets\n      kept\n    }\n  }\n"): typeof import('./graphql').EmoteSlotPreviewDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetEmoteSlotSettings($input: EmoteSlotSettingsInput!) {\n    setEmoteSlotSettings(input: $input) {\n      settings {\n        base\n        step\n        max\n        updatedAt\n        updatedBy {\n          id\n          displayName\n        }\n      }\n      accounts\n      sets\n    }\n  }\n"): typeof import('./graphql').SetEmoteSlotSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment EmoteFields on Emote {\n    id\n    name\n    state\n    processing\n    animated\n    tags\n    host\n    createdAt\n    channelCount\n    visibility\n    approvals {\n      publicListing\n      personalUse\n      listingRequested\n    }\n    flags {\n      zeroWidth\n      private\n      wide\n    }\n    owner {\n      id\n      displayName\n      avatar\n    }\n    deleted {\n      at\n    }\n    files {\n      name\n      format\n      scale\n      width\n      height\n      size\n      isStatic\n    }\n  }\n"): typeof import('./graphql').EmoteFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Search(\n    $query: String!\n    $animated: Boolean\n    $page: Int\n    $perPage: Int\n    $sort: EmoteSort\n    $flags: [EmoteFlag!]\n    $tags: [String!]\n    $exact: Boolean\n    $window: TrendingWindow\n    $after: String\n    $includeDeleted: Boolean\n  ) {\n    searchEmotes(\n      query: $query\n      animated: $animated\n      page: $page\n      perPage: $perPage\n      sort: $sort\n      flags: $flags\n      tags: $tags\n      exact: $exact\n      window: $window\n      after: $after\n      includeDeleted: $includeDeleted\n    ) {\n      total\n      page\n      perPage\n      next\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n"): typeof import('./graphql').SearchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query FindPeople($query: String!, $page: Int, $perPage: Int, $after: String) {\n    searchAccounts(query: $query, page: $page, perPage: $perPage, after: $after) {\n      total\n      page\n      perPage\n      next\n      items {\n        account {\n          id\n          displayName\n          avatar\n        }\n        identities {\n          platform\n          login\n          displayName\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').FindPeopleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Emote($id: String!) {\n    emote(id: $id) {\n      ...EmoteFields\n      mergedInto\n      deleted {\n        at\n        restorableUntil\n        by {\n          id\n          displayName\n          avatar\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteTrending($id: String!, $window: TrendingWindow) {\n    emoteTrending(id: $id, window: $window) {\n      rank\n      channels\n      window\n    }\n  }\n"): typeof import('./graphql').EmoteTrendingDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EventPage($slug: String!) {\n    event(slug: $slug) {\n      id\n      slug\n      title\n      description\n      banner {\n        ...CosmeticImageFields\n      }\n      state\n      claimFrom\n      claimUntil\n      claimRoleName\n      claimOpen\n      holderCount\n      held\n      set {\n        id\n        name\n        capacity\n        emotes {\n          name\n          zeroWidth\n          addedAt\n          emote {\n            ...EmoteFields\n          }\n        }\n      }\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      giftGoals {\n        giftsNeeded\n        countsFrom\n        countsUntil\n        cosmetics {\n          kind\n          id\n          name\n          badge {\n            ...BadgeFields\n          }\n          paint {\n            ...PaintFields\n          }\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').EventPageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyEventGiftProgress($eventId: String!) {\n    myEventGiftProgress(eventId: $eventId) {\n      gifts\n      goals {\n        goalId\n        giftsNeeded\n        gifts\n        reached\n      }\n    }\n  }\n"): typeof import('./graphql').MyEventGiftProgressDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountEventSets($accountId: String!) {\n    accountEventSets(accountId: $accountId) {\n      event {\n        id\n        slug\n        title\n        state\n      }\n      set {\n        id\n        name\n        kind\n        capacity\n        slotsUsed\n        emotes {\n          name\n          emote {\n            ...EmoteFields\n          }\n        }\n      }\n      source\n      earnedAt\n    }\n  }\n"): typeof import('./graphql').AccountEventSetsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ClaimEvent($eventId: String!) {\n    claimEvent(eventId: $eventId) {\n      id\n      held\n      holderCount\n      claimOpen\n    }\n  }\n"): typeof import('./graphql').ClaimEventDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment GlobalSetsFields on GlobalSets {\n    activeId\n    returnSetId\n    returnAt\n    sets {\n      id\n      name\n      emoteCount\n      capacity\n      active\n      createdAt\n    }\n    schedule {\n      setId\n      startsAt\n      endsAt\n      revertSetId\n    }\n  }\n"): typeof import('./graphql').GlobalSetsFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query GlobalSets {\n    globalSets {\n      ...GlobalSetsFields\n    }\n  }\n"): typeof import('./graphql').GlobalSetsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateGlobalSet($name: String!, $copyFrom: String) {\n    createGlobalSet(name: $name, copyFrom: $copyFrom) {\n      id\n      name\n    }\n  }\n"): typeof import('./graphql').CreateGlobalSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetActiveGlobalSet($id: String!) {\n    setActiveGlobalSet(id: $id, keepSchedule: true) {\n      ...GlobalSetsFields\n    }\n  }\n"): typeof import('./graphql').SetActiveGlobalSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ScheduleGlobalSet($id: String!, $startsAt: String!, $endsAt: String) {\n    scheduleGlobalSet(id: $id, startsAt: $startsAt, endsAt: $endsAt) {\n      ...GlobalSetsFields\n    }\n  }\n"): typeof import('./graphql').ScheduleGlobalSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CancelGlobalSetSchedule {\n    cancelGlobalSetSchedule {\n      ...GlobalSetsFields\n    }\n  }\n"): typeof import('./graphql').CancelGlobalSetScheduleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ImportJobFields on ImportJob {\n    id\n    provider\n    state\n    total\n    done\n    imported\n    skipped\n    failed\n    error\n    createdAt\n    finishedAt\n    items {\n      externalId\n      name\n      outcome\n      reason\n      emoteId\n    }\n  }\n"): typeof import('./graphql').ImportJobFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ImportSources {\n    importSources {\n      provider\n      name\n      available\n      reason\n      message\n      importable\n      alreadyImported\n      note\n      runningJobId\n    }\n  }\n"): typeof import('./graphql').ImportSourcesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ImportPreview($provider: ImportProvider!) {\n    importPreview(provider: $provider) {\n      provider\n      note\n      maxPerImport\n      emotes {\n        externalId\n        name\n        tags\n        animated\n        width\n        height\n        originListing\n        originPersonal\n        publicListing\n        personalUse\n        personalReason\n        private\n        zeroWidth\n        notes\n        previewUrl\n        alreadyImported\n        emoteId\n        checked\n      }\n    }\n  }\n"): typeof import('./graphql').ImportPreviewDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartImport($input: StartImportInput!) {\n    startImport(input: $input) {\n      ...ImportJobFields\n    }\n  }\n"): typeof import('./graphql').StartImportDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ImportJob($id: String!) {\n    importJob(id: $id) {\n      ...ImportJobFields\n    }\n  }\n"): typeof import('./graphql').ImportJobDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DismissImportPrompt {\n    dismissImportPrompt\n  }\n"): typeof import('./graphql').DismissImportPromptDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment IssuedTokenFields on IssuedToken {\n    id\n    name\n    createdAt\n    expiresAt\n    expired\n    revealedAt\n    lastUsedAt\n  }\n"): typeof import('./graphql').IssuedTokenFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyIssuedTokens {\n    myIssuedTokens {\n      ...IssuedTokenFields\n    }\n  }\n"): typeof import('./graphql').MyIssuedTokensDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevealIssuedToken($id: String!) {\n    revealIssuedToken(id: $id) {\n      token\n      issuedToken {\n        ...IssuedTokenFields\n      }\n    }\n  }\n"): typeof import('./graphql').RevealIssuedTokenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeIssuedToken($id: String!) {\n    revokeIssuedToken(id: $id)\n  }\n"): typeof import('./graphql').RevokeIssuedTokenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountIssuedTokens($accountId: String!) {\n    accountIssuedTokens(accountId: $accountId) {\n      ...IssuedTokenFields\n      createdById\n    }\n  }\n"): typeof import('./graphql').AccountIssuedTokensDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateIssuedToken($accountId: String!, $input: IssuedTokenInput!) {\n    createIssuedToken(accountId: $accountId, input: $input) {\n      ...IssuedTokenFields\n      createdById\n    }\n  }\n"): typeof import('./graphql').CreateIssuedTokenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteIssuedToken($id: String!) {\n    deleteIssuedToken(id: $id)\n  }\n"): typeof import('./graphql').DeleteIssuedTokenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment IpRestrictionFields on IpRestriction {\n    id\n    address\n    kind\n    reason\n    endsAt\n    createdAt\n    createdBy\n  }\n"): typeof import('./graphql').IpRestrictionFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query LinkedAccounts($accountId: String!) {\n    linkedAccounts(accountId: $accountId) {\n      account {\n        id\n        displayName\n      }\n      confidence\n      reasons {\n        kind\n        address\n        sameDevice\n        accounts\n        lastSeenAt\n      }\n      createdAt\n      blocked\n      uploadsBlocked\n      deleted\n    }\n  }\n"): typeof import('./graphql').LinkedAccountsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountAddresses($accountId: String!) {\n    accountAddresses(accountId: $accountId) {\n      address\n      firstSeenAt\n      lastSeenAt\n      accounts\n      restrictions {\n        ...IpRestrictionFields\n      }\n    }\n  }\n"): typeof import('./graphql').AccountAddressesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query IpRestrictions {\n    ipRestrictions {\n      ...IpRestrictionFields\n    }\n  }\n"): typeof import('./graphql').IpRestrictionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PlaceIpRestriction($input: IpRestrictionInput!) {\n    placeIpRestriction(input: $input) {\n      ...IpRestrictionFields\n    }\n  }\n"): typeof import('./graphql').PlaceIpRestrictionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LiftIpRestriction($id: String!) {\n    liftIpRestriction(id: $id)\n  }\n"): typeof import('./graphql').LiftIpRestrictionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteModifiers($ids: [ID!]!, $perPage: Int) {\n    emoteModifiers {\n      code\n      name\n      moving\n    }\n    featured: emotes(ids: $ids) {\n      id\n      name\n      host\n      animated\n      processing\n      flags {\n        wide\n        zeroWidth\n      }\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n    searchEmotes(query: \"\", perPage: $perPage, animated: false) {\n      items {\n        id\n        name\n        host\n        animated\n        processing\n        flags {\n          wide\n          zeroWidth\n        }\n        files {\n          name\n          width\n          height\n          isStatic\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteModifiersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyChannels {\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      modifiers\n      account {\n        id\n        displayName\n      }\n    }\n    mySets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      separateSets\n      allowPersonalEmotes\n      modifiers\n      account {\n        id\n        displayName\n      }\n    }\n    editorSets {\n      id\n      name\n      kind\n      owner {\n        id\n      }\n    }\n    editorOf {\n      account {\n        id\n      }\n      permissions\n    }\n  }\n"): typeof import('./graphql').MyChannelsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateChannel($platform: Platform!, $id: String!, $input: UpdateChannelSettingsInput!) {\n    updateChannelSettings(platform: $platform, id: $id, input: $input) {\n      activeSetId\n      allowPersonalEmotes\n      modifiers\n    }\n  }\n"): typeof import('./graphql').UpdateChannelDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyEmotes($page: Int, $perPage: Int) {\n    myEmotes(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...EmoteFields\n      }\n    }\n  }\n"): typeof import('./graphql').MyEmotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateEmote($id: String!, $input: UpdateEmoteInput!) {\n    updateEmote(id: $id, input: $input) {\n      ...EmoteFields\n    }\n  }\n"): typeof import('./graphql').UpdateEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteEmote($id: String!) {\n    deleteEmote(id: $id)\n  }\n"): typeof import('./graphql').DeleteEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query NameRules {\n    nameRules {\n      scripts {\n        id\n        name\n        sample\n        enabled\n      }\n      symbols\n      updatedAt\n      updatedBy {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').NameRulesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetNameScripts($blocked: [String!]!) {\n    setNameScripts(blocked: $blocked) {\n      scripts {\n        id\n        name\n        sample\n        enabled\n      }\n      symbols\n      updatedAt\n      updatedBy {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').SetNameScriptsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment OfflineScreenFields on OfflineScreen {\n    id\n    state\n    progress\n    errorCode\n    error\n    animated\n    width\n    height\n    durationMs\n    flashing\n    createdAt\n    posterUrl\n    files {\n      height\n      url\n      bytes\n    }\n  }\n"): typeof import('./graphql').OfflineScreenFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment MyOfflineScreensFields on MyOfflineScreens {\n    enabled\n    subscribed\n    twitch\n    kick\n    uploadsLeft\n    current {\n      ...OfflineScreenFields\n    }\n    history {\n      ...OfflineScreenFields\n    }\n    blocked {\n      until\n    }\n    limits {\n      maxBytes\n      minDurationMs\n      maxDurationMs\n      minWidth\n      minHeight\n      maxWidth\n      maxHeight\n      history\n      uploadsPerDay\n      formats\n    }\n  }\n"): typeof import('./graphql').MyOfflineScreensFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyOfflineScreens {\n    myOfflineScreens {\n      ...MyOfflineScreensFields\n    }\n  }\n"): typeof import('./graphql').MyOfflineScreensDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetOfflineScreen($id: String) {\n    setOfflineScreen(id: $id) {\n      ...MyOfflineScreensFields\n    }\n  }\n"): typeof import('./graphql').SetOfflineScreenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetOfflineScreenPlatforms($twitch: Boolean, $kick: Boolean) {\n    setOfflineScreenPlatforms(twitch: $twitch, kick: $kick) {\n      ...MyOfflineScreensFields\n    }\n  }\n"): typeof import('./graphql').SetOfflineScreenPlatformsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteOfflineScreen($id: String!) {\n    deleteOfflineScreen(id: $id) {\n      ...MyOfflineScreensFields\n    }\n  }\n"): typeof import('./graphql').DeleteOfflineScreenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AdminOfflineScreenFields on AdminOfflineScreen {\n    shown\n    screens\n    current {\n      ...OfflineScreenFields\n    }\n    restriction {\n      id\n      until\n      reason\n      createdAt\n      createdBy {\n        id\n        displayName\n      }\n    }\n  }\n"): typeof import('./graphql').AdminOfflineScreenFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountOfflineScreen($accountId: String!) {\n    accountOfflineScreen(accountId: $accountId) {\n      ...AdminOfflineScreenFields\n    }\n  }\n"): typeof import('./graphql').AccountOfflineScreenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveAccountOfflineScreen($accountId: String!, $id: String, $reason: String!) {\n    removeAccountOfflineScreen(accountId: $accountId, id: $id, reason: $reason)\n  }\n"): typeof import('./graphql').RemoveAccountOfflineScreenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RestrictOfflineScreenUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {\n    restrictOfflineScreenUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {\n      ...AdminOfflineScreenFields\n    }\n  }\n"): typeof import('./graphql').RestrictOfflineScreenUploadsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LiftOfflineScreenRestriction($accountId: String!) {\n    liftOfflineScreenRestriction(accountId: $accountId) {\n      ...AdminOfflineScreenFields\n    }\n  }\n"): typeof import('./graphql').LiftOfflineScreenRestrictionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query OfflineScreenQueue($tab: OfflineScreenTab!, $after: String, $perPage: Int) {\n    offlineScreenQueue(tab: $tab, after: $after, perPage: $perPage) {\n      next\n      items {\n        id\n        at\n        framesUrl\n        shown\n        openReports\n        reasons\n        sha256\n        blocked\n        account {\n          id\n          displayName\n          avatar\n        }\n        removedBy {\n          id\n          displayName\n        }\n        screen {\n          ...OfflineScreenFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').OfflineScreenQueueDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BlockedOfflineScreens {\n    blockedOfflineScreens {\n      total\n      items {\n        sha256\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').BlockedOfflineScreensDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LiftOfflineScreenBlock($sha256: String!) {\n    liftOfflineScreenBlock(sha256: $sha256)\n  }\n"): typeof import('./graphql').LiftOfflineScreenBlockDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PersonalLists {\n    hiddenEmotes {\n      emoteId\n    }\n    hiddenCreators {\n      accountId\n    }\n  }\n"): typeof import('./graphql').PersonalListsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query HiddenLists {\n    hiddenEmotes {\n      emoteId\n      hiddenAt\n      emote {\n        ...EmoteFields\n      }\n    }\n    hiddenCreators {\n      accountId\n      hiddenAt\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').HiddenListsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation HideEmote($id: String!) {\n    hideEmote(id: $id)\n  }\n"): typeof import('./graphql').HideEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UnhideEmote($id: String!) {\n    unhideEmote(id: $id)\n  }\n"): typeof import('./graphql').UnhideEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation HideCreator($accountId: String!) {\n    hideCreator(accountId: $accountId)\n  }\n"): typeof import('./graphql').HideCreatorDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UnhideCreator($accountId: String!) {\n    unhideCreator(accountId: $accountId)\n  }\n"): typeof import('./graphql').UnhideCreatorDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment PlannerFields on PlannerTask {\n    id title notes milestone assigneeId assigneeName deadline status revision\n  }\n"): typeof import('./graphql').PlannerFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PlannerTasks {\n    plannerTasks { ...PlannerFields }\n  }\n"): typeof import('./graphql').PlannerTasksDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SavePlannerTask($input: PlannerTaskInput!, $id: String, $revision: Int) {\n    savePlannerTask(input: $input, id: $id, revision: $revision) { ...PlannerFields }\n  }\n"): typeof import('./graphql').SavePlannerTaskDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeletePlannerTask($id: String!, $revision: Int!) {\n    deletePlannerTask(id: $id, revision: $revision) { ...PlannerFields }\n  }\n"): typeof import('./graphql').DeletePlannerTaskDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountRoles($accountId: String!) {\n    accountRoles(accountId: $accountId) {\n      id\n      name\n      position\n      color\n    }\n  }\n"): typeof import('./graphql').AccountRolesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountEditors($accountId: String) {\n    accountEditors(accountId: $accountId) {\n      ...AccountEditorFields\n    }\n  }\n"): typeof import('./graphql').AccountEditorsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EditorOf {\n    editorOf {\n      account {\n        id\n        displayName\n        avatar\n      }\n      permissions\n      allSets\n    }\n  }\n"): typeof import('./graphql').EditorOfDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountSets($accountId: String!) {\n    accountSets(accountId: $accountId, preview: 12) {\n      id\n      name\n      kind\n      capacity\n      slotsUsed\n      active\n      preview {\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').AccountSetsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ProfileMine {\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n    }\n    mySets {\n      ...SetFields\n    }\n  }\n"): typeof import('./graphql').ProfileMineDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ProfileEdited {\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n    editorSets {\n      ...SetFields\n    }\n  }\n"): typeof import('./graphql').ProfileEditedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ReportedPictureFields on ReportedPicture {\n    sha256\n    current\n    blocked\n    account {\n      id\n      displayName\n      avatar\n    }\n    picture {\n      id\n      state\n      animated\n      width\n      height\n      createdAt\n      files {\n        ...AvatarFiles\n      }\n    }\n  }\n"): typeof import('./graphql').ReportedPictureFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ReportFields on Report {\n    id\n    kind\n    reason\n    reporterId\n    state\n    resolution\n    createdAt\n    resolvedAt\n    emote {\n      ...EmoteFields\n    }\n    picture {\n      ...ReportedPictureFields\n    }\n    offlineScreen {\n      ...OfflineScreenFields\n    }\n  }\n"): typeof import('./graphql').ReportFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ReportQueue($page: Int, $perPage: Int) {\n    reportQueue(page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        kind\n        reason\n        reporterId\n        state\n        createdAt\n        emote {\n          ...EmoteFields\n        }\n        sameFile {\n          id\n          name\n          state\n          deleted\n          owner {\n            id\n            displayName\n          }\n        }\n        picture {\n          ...ReportedPictureFields\n        }\n        offlineScreen {\n          ...OfflineScreenFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').ReportQueueDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ResolveReport($id: String!, $action: ReportAction!, $note: String, $seenName: String, $seenTags: [String!]) {\n    resolveReport(id: $id, action: $action, note: $note, seenName: $seenName, seenTags: $seenTags) {\n      id\n      state\n    }\n  }\n"): typeof import('./graphql').ResolveReportDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ReportPicture($accountId: String!, $reason: String!) {\n    reportPicture(accountId: $accountId, reason: $reason) {\n      id\n    }\n  }\n"): typeof import('./graphql').ReportPictureDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BlockedEmoteFiles($sha256: String, $page: Int, $perPage: Int) {\n    blockedEmoteFiles(sha256: $sha256, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        sha256\n        reason\n        emoteId\n        emoteName\n        createdAt\n        createdBy {\n          id\n          displayName\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').BlockedEmoteFilesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LiftEmoteFileBlock($id: String!, $reason: String) {\n    liftEmoteFileBlock(id: $id, reason: $reason)\n  }\n"): typeof import('./graphql').LiftEmoteFileBlockDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ReviewEmotes($ids: [String!]!, $verdict: ReviewVerdict!, $visibility: EmoteVisibility, $reason: String, $seen: [SeenEmote!]) {\n    reviewEmotes(ids: $ids, verdict: $verdict, visibility: $visibility, reason: $reason, seen: $seen) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n"): typeof import('./graphql').ReviewEmotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {\n    reviewApprovals(ids: $ids, input: $input, seen: $seen, idempotencyKey: $idempotencyKey) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n"): typeof import('./graphql').ReviewApprovalsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RequeueEmotes($ids: [String!]!) {\n    requeueEmotes(ids: $ids) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n"): typeof import('./graphql').RequeueEmotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetEmoteFlags($id: String!, $input: EmoteFlagsInput!) {\n    setEmoteFlags(id: $id, input: $input) {\n      ...EmoteFields\n    }\n  }\n"): typeof import('./graphql').SetEmoteFlagsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DismissReports($ids: [String!]!, $note: String) {\n    dismissReports(ids: $ids, note: $note) {\n      done\n      failed {\n        id\n        code\n        message\n      }\n    }\n  }\n"): typeof import('./graphql').DismissReportsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteDuplicates($emoteId: String!) {\n    emoteDuplicates(emoteId: $emoteId) {\n      sameFile\n      similarity\n      picture\n      emote {\n        ...EmoteFields\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteDuplicatesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ReviewReasons {\n    reviewReasons\n  }\n"): typeof import('./graphql').ReviewReasonsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetReviewReasons($reasons: [String!]!) {\n    setReviewReasons(reasons: $reasons)\n  }\n"): typeof import('./graphql').SetReviewReasonsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountsByLogin($logins: [String!]!) {\n    accountsByLogin(logins: $logins) {\n      login\n      problem\n      account {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').AccountsByLoginDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmotesWithSameFile($sha256: String!) {\n    emotesWithSameFile(sha256: $sha256) {\n      id\n      name\n      owner {\n        id\n        displayName\n      }\n    }\n  }\n"): typeof import('./graphql').EmotesWithSameFileDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AdminCounts($review: Boolean!, $reports: Boolean!, $personal: Boolean!, $bugs: Boolean!, $screens: Boolean!) {\n    reviewQueue(page: 1, perPage: 1) @include(if: $review) {\n      total\n      counts {\n        personal\n      }\n    }\n    personalQueue: reviewQueue(page: 1, perPage: 1, filter: { tab: PERSONAL }) @include(if: $personal) {\n      total\n    }\n    reportQueue(page: 1, perPage: 1) @include(if: $reports) {\n      total\n    }\n    bugReportCounts @include(if: $bugs) {\n      open\n      inProgress\n    }\n    reportedOfflineScreens @include(if: $screens)\n    globalSet {\n      id\n    }\n  }\n"): typeof import('./graphql').AdminCountsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ReviewQueue($page: Int, $perPage: Int, $filter: ReviewQueueFilter, $order: ReviewQueueOrder) {\n    reviewQueue(page: $page, perPage: $perPage, filter: $filter, order: $order) {\n      total\n      counts {\n        pending\n        public\n        limited\n        personal\n      }\n      subscriberIds\n      items {\n        ...EmoteFields\n        uploadCountry\n        uploadRegion\n        nameScript\n        frameCount\n      }\n    }\n  }\n"): typeof import('./graphql').ReviewQueueDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ReviewQueueFacets($filter: ReviewQueueFilter) {\n    reviewQueueFacets(filter: $filter) {\n      regions {\n        key\n        count\n      }\n      countries {\n        key\n        count\n      }\n      scripts {\n        key\n        count\n      }\n    }\n  }\n"): typeof import('./graphql').ReviewQueueFacetsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation Approve($id: String!, $visibility: EmoteVisibility, $seenName: String, $seenTags: [String!]) {\n    approveEmote(id: $id, visibility: $visibility, seenName: $seenName, seenTags: $seenTags) {\n      id\n      state\n      visibility\n    }\n  }\n"): typeof import('./graphql').ApproveDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteHistory($emoteId: String!) {\n    emoteHistory(emoteId: $emoteId) {\n      id\n      actorId\n      action\n      before\n      after\n      createdAt\n    }\n  }\n"): typeof import('./graphql').EmoteHistoryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteNotes($emoteId: String!) {\n    emoteNotes(emoteId: $emoteId) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n"): typeof import('./graphql').EmoteNotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddEmoteNote($emoteId: String!, $body: String!) {\n    addEmoteNote(emoteId: $emoteId, body: $body) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n"): typeof import('./graphql').AddEmoteNoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteEmoteNote($id: String!) {\n    deleteEmoteNote(id: $id)\n  }\n"): typeof import('./graphql').DeleteEmoteNoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ReviewUploaderNames($accountIds: [String!]!) {\n    accountCosmetics(accountIds: $accountIds, withNameColor: true) {\n      accountId\n      paint {\n        ...PaintFields\n      }\n      nameColor\n    }\n  }\n"): typeof import('./graphql').ReviewUploaderNamesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyKarma {\n    myKarma {\n      ...KarmaFields\n    }\n  }\n"): typeof import('./graphql').MyKarmaDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountKarma($accountId: String!) {\n    accountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n  }\n"): typeof import('./graphql').AccountKarmaDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ResetAccountKarma($accountId: String!) {\n    resetAccountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n  }\n"): typeof import('./graphql').ResetAccountKarmaDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment KarmaHistoryFields on KarmaHistory {\n    events {\n      at\n      kind\n      delta\n      pointsAfter\n      streakAfter\n      emoteId\n      emoteName\n      derived\n    }\n    series {\n      at\n      points\n    }\n  }\n"): typeof import('./graphql').KarmaHistoryFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyKarmaHistory($first: Int) {\n    myKarma {\n      ...KarmaFields\n    }\n    myKarmaHistory(first: $first) {\n      ...KarmaHistoryFields\n    }\n  }\n"): typeof import('./graphql').MyKarmaHistoryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountKarmaHistory($accountId: String!, $first: Int) {\n    accountKarma(accountId: $accountId) {\n      ...KarmaFields\n    }\n    accountKarmaHistory(accountId: $accountId, first: $first) {\n      ...KarmaHistoryFields\n    }\n  }\n"): typeof import('./graphql').AccountKarmaHistoryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment KarmaFields on UploaderKarma {\n    points\n    streak\n    nextApprovalAdds\n    threshold\n    floor\n    instantApproval\n    lastApprovedAt\n    nextDecayAt\n    paused\n  }\n"): typeof import('./graphql').KarmaFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountInstantApproval($accountId: String!) {\n    accountInstantApproval(accountId: $accountId) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n"): typeof import('./graphql').AccountInstantApprovalDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetInstantApproval($accountId: String!, $enabled: Boolean!) {\n    setInstantApproval(accountId: $accountId, enabled: $enabled) {\n      accountId\n      enabled\n      since\n      by\n    }\n  }\n"): typeof import('./graphql').SetInstantApprovalDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment RoleFields on Role {\n    id\n    name\n    description\n    position\n    permissions\n    denies\n    public\n    invisible\n    color\n    builtIn\n    locked\n    editable\n    movable\n    lockable\n    assignable\n  }\n"): typeof import('./graphql').RoleFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Roles {\n    roles {\n      ...RoleFields\n    }\n    permissions\n  }\n"): typeof import('./graphql').RolesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment RoleLimitFields on RoleLimit {\n    key\n    group\n    default\n    max\n    windowSeconds\n    value\n  }\n"): typeof import('./graphql').RoleLimitFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query LimitDefaults {\n    limitDefaults {\n      ...RoleLimitFields\n    }\n  }\n"): typeof import('./graphql').LimitDefaultsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query RoleLimits($id: String!) {\n    roleLimits(id: $id) {\n      ...RoleLimitFields\n    }\n  }\n"): typeof import('./graphql').RoleLimitsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetRoleLimits($id: String!, $limits: [RoleLimitInput!]!) {\n    setRoleLimits(id: $id, limits: $limits) {\n      ...RoleLimitFields\n    }\n  }\n"): typeof import('./graphql').SetRoleLimitsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query UploadQuota($ownerId: String) {\n    uploadQuota(ownerId: $ownerId) {\n      accountId\n      pending\n      pendingMax\n      uploadsThisHour\n      uploadsPerHour\n      maxBytes\n      maxSide\n      maxFrames\n      maxFps\n      maxAspect\n      maxTall\n      instantApproval\n    }\n  }\n"): typeof import('./graphql').UploadQuotaDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment MediaLimitFields on MediaLimits {\n    maxBytes\n    maxSide\n    maxFrames\n    maxFps\n    maxTotalPixels\n    maxDurationMs\n    minSide\n    maxAspect\n    maxTall\n    maxServedSide\n  }\n"): typeof import('./graphql').MediaLimitFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PublicLimits {\n    limits {\n      emote { ...MediaLimitFields }\n      badge { ...MediaLimitFields }\n      paint { ...MediaLimitFields }\n      names {\n        emote { min max }\n        set { min max }\n        badge { min max }\n        paint { min max }\n        tooltip { min max }\n      }\n      tags { max maxLen }\n      rates { key count windowSeconds }\n      account { key default effective windowSeconds }\n    }\n  }\n"): typeof import('./graphql').PublicLimitsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateRole($input: CreateRoleInput!) {\n    createRole(input: $input) {\n      ...RoleFields\n    }\n  }\n"): typeof import('./graphql').CreateRoleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateRole($id: String!, $input: UpdateRoleInput!) {\n    updateRole(id: $id, input: $input) {\n      ...RoleFields\n    }\n  }\n"): typeof import('./graphql').UpdateRoleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetRoleLocked($id: String!, $locked: Boolean!) {\n    setRoleLocked(id: $id, locked: $locked) {\n      ...RoleFields\n    }\n  }\n"): typeof import('./graphql').SetRoleLockedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteRole($id: String!) {\n    deleteRole(id: $id)\n  }\n"): typeof import('./graphql').DeleteRoleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query QuickSearch($query: String!, $includeDeleted: Boolean) {\n    quickSearch(query: $query, includeDeleted: $includeDeleted) {\n      emotes {\n        ...EmoteFields\n      }\n      users {\n        account {\n          id\n          displayName\n          avatar\n        }\n        identities {\n          platform\n          login\n          displayName\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').QuickSearchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EditableChannels {\n    myEditableChannels {\n      role\n      channel {\n        platform\n        login\n        account {\n          id\n          displayName\n          avatar\n        }\n      }\n      onlySets {\n        id\n        name\n      }\n    }\n  }\n"): typeof import('./graphql').EditableChannelsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SeasonFields on Season {\n    id\n    key\n    name\n    defaultStart\n    defaultEnd\n    moving\n    retired\n    years {\n      year\n      startsOn\n      endsOn\n    }\n  }\n"): typeof import('./graphql').SeasonFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SeasonalLinkFields on SeasonalLink {\n    id\n    state\n    season {\n      ...SeasonFields\n    }\n    version {\n      ...EmoteFields\n    }\n    original {\n      ...EmoteFields\n    }\n    familyId\n    similarity\n    needsSecond\n    nearIdentical\n    source\n    creator {\n      id\n      displayName\n      avatar\n    }\n    firstReviewer {\n      id\n      displayName\n      avatar\n    }\n    firstReviewedAt\n    secondReviewer {\n      id\n      displayName\n      avatar\n    }\n    decidedBy {\n      id\n      displayName\n      avatar\n    }\n    decidedAt\n    reason\n    pulledAt\n    openReports\n    versionListed\n    fileChanged\n    served\n    createdAt\n    queuedAt\n  }\n"): typeof import('./graphql').SeasonalLinkFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment EmoteFamilyFields on EmoteFamily {\n    id\n    members {\n      ...EmoteFields\n    }\n  }\n"): typeof import('./graphql').EmoteFamilyFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Seasons($includeRetired: Boolean! = false) {\n    seasons(includeRetired: $includeRetired) {\n      ...SeasonFields\n    }\n  }\n"): typeof import('./graphql').SeasonsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteSeasonal($id: String!) {\n    emoteSeasonal(id: $id) {\n      versions {\n        linkId\n        season {\n          ...SeasonFields\n        }\n        emote {\n          ...EmoteFields\n        }\n      }\n      versionOf {\n        linkId\n        season {\n          ...SeasonFields\n        }\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteSeasonalDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SeasonalPermit {\n    seasonalPermit {\n      allowed\n      code\n      message\n      reviewer\n      allowedFrom\n    }\n  }\n"): typeof import('./graphql').SeasonalPermitDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SuggestSeasonalVersion($input: SuggestSeasonalInput!) {\n    suggestSeasonalVersion(input: $input) {\n      id\n      state\n    }\n  }\n"): typeof import('./graphql').SuggestSeasonalVersionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ReportSeasonalLink($id: String!, $reason: String!) {\n    reportSeasonalLink(id: $id, reason: $reason)\n  }\n"): typeof import('./graphql').ReportSeasonalLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SeasonalQueue($section: SeasonalQueueSection! = PENDING, $page: Int! = 1, $perPage: Int! = 50) {\n    seasonalQueue(section: $section, page: $page, perPage: $perPage) {\n      total\n      page\n      perPage\n      items {\n        ...SeasonalLinkFields\n      }\n    }\n  }\n"): typeof import('./graphql').SeasonalQueueDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SeasonalLink($id: String!) {\n    seasonalLink(id: $id) {\n      link {\n        ...SeasonalLinkFields\n      }\n      family {\n        ...EmoteFamilyFields\n      }\n      reports {\n        id\n        reporter {\n          id\n          displayName\n          avatar\n        }\n        reason\n        state\n        createdAt\n        resolvedAt\n      }\n      otherLinks {\n        ...SeasonalLinkFields\n      }\n    }\n  }\n"): typeof import('./graphql').SeasonalLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SeasonalCounts {\n    seasonalCounts {\n      pending\n      secondApproval\n      reported\n    }\n  }\n"): typeof import('./graphql').SeasonalCountsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ApproveSeasonalLink($id: String!) {\n    approveSeasonalLink(id: $id) {\n      ...SeasonalLinkFields\n    }\n  }\n"): typeof import('./graphql').ApproveSeasonalLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RejectSeasonalLink($id: String!, $reason: String) {\n    rejectSeasonalLink(id: $id, reason: $reason) {\n      ...SeasonalLinkFields\n    }\n  }\n"): typeof import('./graphql').RejectSeasonalLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSeasonalLink($id: String!, $input: SeasonalLinkChange!) {\n    updateSeasonalLink(id: $id, input: $input) {\n      ...SeasonalLinkFields\n    }\n  }\n"): typeof import('./graphql').UpdateSeasonalLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation KeepSeasonalLink($id: String!) {\n    keepSeasonalLink(id: $id) {\n      ...SeasonalLinkFields\n    }\n  }\n"): typeof import('./graphql').KeepSeasonalLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteFamily($emoteId: String!) {\n    emoteFamily(emoteId: $emoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n"): typeof import('./graphql').EmoteFamilyDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EmoteFamilySuggestions($emoteId: String!) {\n    emoteFamilySuggestions(emoteId: $emoteId) {\n      similarity\n      sameFile\n      emote {\n        ...EmoteFields\n      }\n    }\n  }\n"): typeof import('./graphql').EmoteFamilySuggestionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddEmoteFamilyMember($emoteId: String!, $memberId: String!) {\n    addEmoteFamilyMember(emoteId: $emoteId, memberId: $memberId) {\n      ...EmoteFamilyFields\n    }\n  }\n"): typeof import('./graphql').AddEmoteFamilyMemberDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveEmoteFamilyMember($emoteId: String!) {\n    removeEmoteFamilyMember(emoteId: $emoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n"): typeof import('./graphql').RemoveEmoteFamilyMemberDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation MergeEmoteFamilies($intoEmoteId: String!, $fromEmoteId: String!) {\n    mergeEmoteFamilies(intoEmoteId: $intoEmoteId, fromEmoteId: $fromEmoteId) {\n      ...EmoteFamilyFields\n    }\n  }\n"): typeof import('./graphql').MergeEmoteFamiliesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateSeason($input: SeasonInput!) {\n    createSeason(input: $input) {\n      ...SeasonFields\n    }\n  }\n"): typeof import('./graphql').CreateSeasonDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSeason($id: String!, $input: SeasonUpdate!) {\n    updateSeason(id: $id, input: $input) {\n      ...SeasonFields\n    }\n  }\n"): typeof import('./graphql').UpdateSeasonDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetSeasonYear($id: String!, $year: Int!, $startsOn: String!, $endsOn: String!) {\n    setSeasonYear(id: $id, year: $year, startsOn: $startsOn, endsOn: $endsOn) {\n      ...SeasonFields\n    }\n  }\n"): typeof import('./graphql').SetSeasonYearDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ClearSeasonYear($id: String!, $year: Int!) {\n    clearSeasonYear(id: $id, year: $year) {\n      ...SeasonFields\n    }\n  }\n"): typeof import('./graphql').ClearSeasonYearDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteSeason($id: String!) {\n    deleteSeason(id: $id)\n  }\n"): typeof import('./graphql').DeleteSeasonDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SetFields on EmoteSet {\n    id\n    name\n    kind\n    isDefault\n    isExtra\n    visibility\n    capacity\n    slotsUsed\n    owner {\n      id\n      displayName\n      avatar\n    }\n  }\n"): typeof import('./graphql').SetFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MySets {\n    mySets {\n      ...SetFields\n    }\n    editorSets {\n      ...SetFields\n    }\n    editorOf {\n      account {\n        id\n        displayName\n      }\n      permissions\n    }\n  }\n"): typeof import('./graphql').MySetsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MySetMembers {\n    mySets {\n      id\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n    editorSets {\n      id\n      emotes {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').MySetMembersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetEmotes($id: String!, $query: String, $page: Int, $perPage: Int) {\n    setEmotes(id: $id, query: $query, page: $page, perPage: $perPage) {\n      total\n      items {\n        name\n        zeroWidth\n        addedAt\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').SetEmotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetSlots($id: String!, $page: Int, $perPage: Int) {\n    set(id: $id) {\n      id\n      capacity\n      slotsUsed\n    }\n    setEmotes(id: $id, page: $page, perPage: $perPage) {\n      total\n      items {\n        name\n        emote {\n          id\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').SetSlotsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateSet($input: CreateSetInput!) {\n    createSet(input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').CreateSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSet($id: String!, $input: UpdateSetInput!) {\n    updateSet(id: $id, input: $input) {\n      id\n      name\n      visibility\n      capacity\n      capacityOverride\n      tags\n    }\n  }\n"): typeof import('./graphql').UpdateSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteSet($id: String!) {\n    deleteSet(id: $id)\n  }\n"): typeof import('./graphql').DeleteSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetCapacityRange($id: String!) {\n    setCapacityRange(id: $id) {\n      min\n      max\n      ownerMax\n      used\n      staff\n      unlocked\n    }\n  }\n"): typeof import('./graphql').SetCapacityRangeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetMenu($id: String!) {\n    setCapacityRange(id: $id) {\n      min\n      max\n      ownerMax\n      used\n      staff\n      unlocked\n    }\n    editorOf {\n      account {\n        id\n      }\n      permissions\n      allSets\n      setIds\n    }\n    myChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n    editorChannels {\n      platform\n      platformChannelId\n      login\n      activeSetId\n      account {\n        id\n      }\n    }\n  }\n"): typeof import('./graphql').SetMenuDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddSetEmote($setId: String!, $emoteId: String!, $input: AddSetEmoteInput) {\n    addSetEmote(setId: $setId, emoteId: $emoteId, input: $input) {\n      name\n    }\n  }\n"): typeof import('./graphql').AddSetEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSetEmote($setId: String!, $emoteId: String!, $name: String, $input: UpdateSetEmoteInput!) {\n    updateSetEmote(setId: $setId, emoteId: $emoteId, name: $name, input: $input) {\n      name\n      zeroWidth\n    }\n  }\n"): typeof import('./graphql').UpdateSetEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveSetEmote($setId: String!, $emoteId: String!, $name: String) {\n    removeSetEmote(setId: $setId, emoteId: $emoteId, name: $name)\n  }\n"): typeof import('./graphql').RemoveSetEmoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveSetEditor($setId: String!, $accountId: String!) {\n    removeSetEditor(setId: $setId, accountId: $accountId)\n  }\n"): typeof import('./graphql').RemoveSetEditorDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetHistory($setId: String!) {\n    setHistory(setId: $setId) {\n      version\n      actions { actorId actorName action name nextName at }\n      snapshots { at total added removed unavailable }\n    }\n  }\n"): typeof import('./graphql').SetHistoryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RestoreSetSnapshot($setId: String!, $at: String!, $expectedVersion: String!) {\n    restoreSetSnapshot(setId: $setId, at: $at, expectedVersion: $expectedVersion)\n  }\n"): typeof import('./graphql').RestoreSetSnapshotDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SetSchedulesFields on SetSchedules {\n    schedules {\n      id\n      setId\n      setName\n      kind\n      timeZone\n      startsAt\n      endsAt\n      days\n      startTime\n      endTime\n    }\n    activeSetId\n    activeSetName\n    runningId\n    returnSetId\n    next {\n      at\n      starts\n      setId\n      setName\n    }\n  }\n"): typeof import('./graphql').SetSchedulesFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ChannelSetSchedules($platform: Platform!, $id: String!) {\n    channelSetSchedules(platform: $platform, id: $id) {\n      ...SetSchedulesFields\n    }\n  }\n"): typeof import('./graphql').ChannelSetSchedulesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddSetSchedule($platform: Platform!, $id: String!, $input: SetScheduleInput!) {\n    addSetSchedule(platform: $platform, id: $id, input: $input) {\n      ...SetSchedulesFields\n    }\n  }\n"): typeof import('./graphql').AddSetScheduleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveSetSchedule($platform: Platform!, $id: String!, $scheduleId: String!) {\n    removeSetSchedule(platform: $platform, id: $id, scheduleId: $scheduleId) {\n      ...SetSchedulesFields\n    }\n  }\n"): typeof import('./graphql').RemoveSetScheduleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SetThemesFields on SetThemes {\n    setId\n    themes {\n      id\n      name\n      season {\n        ...SeasonFields\n      }\n      automatic\n      timeZone\n      versions\n      runningUntil\n    }\n    activeId\n    endsWithSeason\n  }\n"): typeof import('./graphql').SetThemesFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetThemes($setId: String!) {\n    setThemes(setId: $setId) {\n      ...SetThemesFields\n    }\n  }\n"): typeof import('./graphql').SetThemesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetThemeSlots($themeId: String!) {\n    setThemeSlots(themeId: $themeId) {\n      name\n      emote {\n        ...EmoteFields\n      }\n      version {\n        ...EmoteFields\n      }\n      suggestions {\n        ...EmoteFields\n      }\n    }\n  }\n"): typeof import('./graphql').SetThemeSlotsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateSetTheme($setId: String!, $season: String, $name: String) {\n    createSetTheme(setId: $setId, season: $season, name: $name) {\n      ...SetThemesFields\n    }\n  }\n"): typeof import('./graphql').CreateSetThemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSetTheme($id: String!, $name: String, $automatic: Boolean, $timeZone: String) {\n    updateSetTheme(id: $id, name: $name, automatic: $automatic, timeZone: $timeZone) {\n      ...SetThemesFields\n    }\n  }\n"): typeof import('./graphql').UpdateSetThemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SwitchSetTheme($setId: String!, $themeId: String, $untilSeasonEnds: Boolean!) {\n    switchSetTheme(setId: $setId, themeId: $themeId, untilSeasonEnds: $untilSeasonEnds) {\n      ...SetThemesFields\n    }\n  }\n"): typeof import('./graphql').SwitchSetThemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PickSetThemeVersion($themeId: String!, $name: String!, $emoteId: String) {\n    pickSetThemeVersion(themeId: $themeId, name: $name, emoteId: $emoteId) {\n      ...SetThemesFields\n    }\n  }\n"): typeof import('./graphql').PickSetThemeVersionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteSetTheme($id: String!) {\n    deleteSetTheme(id: $id) {\n      ...SetThemesFields\n    }\n  }\n"): typeof import('./graphql').DeleteSetThemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PublicSet($id: String!, $emotesUpTo: Int) {\n    set(id: $id, emotesUpTo: $emotesUpTo) {\n      id\n      name\n      kind\n      isDefault\n      isExtra\n      visibility\n      capacity\n      capacityOverride\n      slotsUsed\n      tags\n      createdAt\n      version\n      owner {\n        id\n        displayName\n        avatar\n      }\n      emotes {\n        name\n        zeroWidth\n        addedAt\n        emote {\n          ...EmoteFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').PublicSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetChanges($id: String!, $since: Int!) {\n    setChanges(id: $id, since: $since) {\n      version\n      full\n      removedNames\n      added {\n        ...SetMemberFields\n      }\n      renamed {\n        ...SetMemberFields\n      }\n      updated {\n        ...SetMemberFields\n      }\n    }\n  }\n"): typeof import('./graphql').SetChangesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SetMemberFields on SetEmote {\n    name\n    zeroWidth\n    addedAt\n    emote {\n      ...EmoteFields\n    }\n  }\n"): typeof import('./graphql').SetMemberFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetEditors($id: String!) {\n    setEditors(setId: $id) {\n      id\n      displayName\n      avatar\n    }\n  }\n"): typeof import('./graphql').SetEditorsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SetNameClashes($id: String!) {\n    setNameClashes(setId: $id) {\n      channel\n      checked\n      unavailable\n      note\n      clashes {\n        name\n        emote {\n          name\n          emote {\n            ...EmoteFields\n          }\n        }\n        sources {\n          provider\n          scope\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').SetNameClashesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CloneSet($id: String!, $name: String, $visibility: SetVisibility) {\n    cloneSet(id: $id, name: $name, visibility: $visibility) {\n      copied\n      skipped\n      set {\n        id\n        name\n      }\n    }\n  }\n"): typeof import('./graphql').CloneSetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ShopItemFields on ShopItem {\n    id\n    name\n    description\n    priceCents\n    currency\n    polarProductId\n    badges {\n      ...BadgeFields\n    }\n    paints {\n      ...PaintFields\n    }\n    subscriptionDays\n    activeFrom\n    activeTo\n    stockLimit\n    stockLeft\n    visible\n    sortOrder\n    available\n    owned\n    deleted\n  }\n"): typeof import('./graphql').ShopItemFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ShopItems($all: Boolean) {\n    shopItems(all: $all) {\n      ...ShopItemFields\n    }\n  }\n"): typeof import('./graphql').ShopItemsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ShopLayoutFields on ShopLayout {\n    version\n    rest\n    rows {\n      height\n      blocks {\n        width\n        columns\n        itemIds\n      }\n    }\n  }\n"): typeof import('./graphql').ShopLayoutFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ShopLayout($all: Boolean) {\n    shopLayout(all: $all) {\n      ...ShopLayoutFields\n    }\n  }\n"): typeof import('./graphql').ShopLayoutDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveShopLayout($input: ShopLayoutInput!) {\n    saveShopLayout(input: $input) {\n      ...ShopLayoutFields\n    }\n  }\n"): typeof import('./graphql').SaveShopLayoutDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ShopItem($id: String!) {\n    shopItem(id: $id) {\n      ...ShopItemFields\n    }\n  }\n"): typeof import('./graphql').ShopItemDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ShopBannerFields on ShopBanner {\n    text\n    linkUrl\n    tone\n    version\n    enabled\n    startsAt\n    endsAt\n  }\n"): typeof import('./graphql').ShopBannerFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ShopStatus {\n    shopStatus {\n      paused\n      banner {\n        ...ShopBannerFields\n      }\n    }\n  }\n"): typeof import('./graphql').ShopStatusDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ShopSettingsFields on ShopSettings {\n    paused\n    pausedAt\n    banner {\n      ...ShopBannerFields\n    }\n    bannerLive\n    updatedAt\n    updatedBy {\n      id\n      displayName\n    }\n  }\n"): typeof import('./graphql').ShopSettingsFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ShopSettings {\n    shopSettings {\n      ...ShopSettingsFields\n    }\n  }\n"): typeof import('./graphql').ShopSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetShopPaused($paused: Boolean!) {\n    setShopPaused(paused: $paused) {\n      ...ShopSettingsFields\n    }\n  }\n"): typeof import('./graphql').SetShopPausedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetShopBanner($input: ShopBannerInput) {\n    setShopBanner(input: $input) {\n      ...ShopSettingsFields\n    }\n  }\n"): typeof import('./graphql').SetShopBannerDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment OrderFields on Order {\n    id\n    buyer {\n      id\n      displayName\n      avatar\n    }\n    recipient {\n      id\n      displayName\n      avatar\n    }\n    gift\n    itemId\n    itemName\n    status\n    amountCents\n    currency\n    paidTotalCents\n    paidCurrency\n    refundReason\n    createdAt\n    paidAt\n    refundedAt\n    failedAt\n    cart\n    soldOut\n    lines {\n      id\n      itemId\n      itemName\n      amountCents\n      status\n      unfulfilledReason\n      refundReason\n      refundedAt\n      gift\n      recipient {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').OrderFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartCheckout($itemId: String!, $recipient: RecipientInput, $idempotencyKey: String) {\n    startCheckout(itemId: $itemId, recipient: $recipient, idempotencyKey: $idempotencyKey) {\n      order {\n        ...OrderFields\n      }\n      transactionId\n      checkoutUrl\n      environment\n      provider\n    }\n  }\n"): typeof import('./graphql').StartCheckoutDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartCartCheckout($lines: [CartLineInput!]!, $idempotencyKey: String) {\n    startCartCheckout(lines: $lines, idempotencyKey: $idempotencyKey) {\n      order {\n        ...OrderFields\n      }\n      transactionId\n      checkoutUrl\n      environment\n      provider\n    }\n  }\n"): typeof import('./graphql').StartCartCheckoutDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CartGiftCheck($lines: [CartLineInput!]!) {\n    cartGiftCheck(lines: $lines) {\n      itemId\n      recipientId\n      canReceive\n      owned\n      recipient {\n        id\n        displayName\n        avatar\n      }\n    }\n  }\n"): typeof import('./graphql').CartGiftCheckDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Order($id: String!) {\n    order(id: $id) {\n      ...OrderFields\n    }\n  }\n"): typeof import('./graphql').OrderDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyOrders($page: Int, $perPage: Int) {\n    myOrders(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...OrderFields\n      }\n    }\n  }\n"): typeof import('./graphql').MyOrdersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RedeemCode($code: String!, $idempotencyKey: String) {\n    redeemCode(code: $code, idempotencyKey: $idempotencyKey) {\n      name\n      badges {\n        ...BadgeFields\n      }\n      paints {\n        ...PaintFields\n      }\n      subscriptionDays\n      subscriptionEndsAt\n      checkout {\n        transactionId\n        checkoutUrl\n        environment\n        heldUntil\n        renews\n        provider\n        plan\n        freeUntil\n        replaces\n      }\n    }\n  }\n"): typeof import('./graphql').RedeemCodeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateShopItem($input: ShopItemInput!) {\n    createShopItem(input: $input) {\n      ...ShopItemFields\n    }\n  }\n"): typeof import('./graphql').CreateShopItemDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateShopItem($id: String!, $input: ShopItemInput!) {\n    updateShopItem(id: $id, input: $input) {\n      ...ShopItemFields\n    }\n  }\n"): typeof import('./graphql').UpdateShopItemDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteShopItem($id: String!) {\n    deleteShopItem(id: $id)\n  }\n"): typeof import('./graphql').DeleteShopItemDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ArrangeShopItems($ids: [String!]!) {\n    arrangeShopItems(ids: $ids) {\n      ...ShopItemFields\n    }\n  }\n"): typeof import('./graphql').ArrangeShopItemsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AdminOrders($status: OrderStatus, $accountId: String, $itemId: String, $page: Int, $perPage: Int) {\n    orders(status: $status, accountId: $accountId, itemId: $itemId, page: $page, perPage: $perPage) {\n      total\n      items {\n        ...OrderFields\n        provider\n        providerTransactionId\n        refundRejectedAt\n      }\n    }\n  }\n"): typeof import('./graphql').AdminOrdersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefundOrder($id: String!, $reason: String!) {\n    refundOrder(id: $id, reason: $reason) {\n      ...OrderFields\n      provider\n      providerTransactionId\n      refundRejectedAt\n    }\n  }\n"): typeof import('./graphql').RefundOrderDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefundOrderLine($orderId: String!, $lineId: String!, $reason: String!) {\n    refundOrderLine(orderId: $orderId, lineId: $lineId, reason: $reason) {\n      ...OrderFields\n      provider\n      providerTransactionId\n      refundRejectedAt\n    }\n  }\n"): typeof import('./graphql').RefundOrderLineDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment CodeBatchFields on CodeBatch {\n    id\n    name\n    prefix\n    itemId\n    itemName\n    badgeIds\n    paintIds\n    eventIds\n    codeCount\n    usesPerCode\n    redemptions\n    expiresAt\n    disabledAt\n    createdBy {\n      id\n      displayName\n    }\n    createdAt\n    custom\n    customCode\n    codeLength\n    maxUses\n    perAccountLimit\n    startsAt\n    note\n    subscriptionDays\n    skipCheckout\n    autoRenew\n    pending\n    disabledCodes\n    status\n  }\n"): typeof import('./graphql').CodeBatchFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CodeBatches($page: Int, $perPage: Int) {\n    codeBatches(page: $page, perPage: $perPage) {\n      total\n      items {\n        ...CodeBatchFields\n      }\n    }\n  }\n"): typeof import('./graphql').CodeBatchesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateCodeBatch($input: CodeBatchInput!) {\n    createCodeBatch(input: $input) {\n      batch {\n        ...CodeBatchFields\n      }\n      codes\n      revealable\n    }\n  }\n"): typeof import('./graphql').CreateCodeBatchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DisableCodeBatch($id: String!) {\n    disableCodeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n"): typeof import('./graphql').DisableCodeBatchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteCodeBatch($id: String!) {\n    deleteCodeBatch(id: $id)\n  }\n"): typeof import('./graphql').DeleteCodeBatchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation EnableCodeBatch($id: String!) {\n    enableCodeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n"): typeof import('./graphql').EnableCodeBatchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CodeBatch($id: String!) {\n    codeBatch(id: $id) {\n      ...CodeBatchFields\n    }\n  }\n"): typeof import('./graphql').CodeBatchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query RedeemCodes($batchId: String!, $page: Int, $perPage: Int) {\n    redeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        hint\n        uses\n        pending\n        disabledAt\n        createdAt\n        revealable\n      }\n    }\n  }\n"): typeof import('./graphql').RedeemCodesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevealRedeemCodes($batchId: String!, $page: Int, $perPage: Int) {\n    revealRedeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        id\n        hint\n        code\n      }\n    }\n  }\n"): typeof import('./graphql').RevealRedeemCodesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetRedeemCodeDisabled($id: String!, $disabled: Boolean!) {\n    setRedeemCodeDisabled(id: $id, disabled: $disabled) {\n      id\n      hint\n      uses\n      pending\n      disabledAt\n      createdAt\n      revealable\n    }\n  }\n"): typeof import('./graphql').SetRedeemCodeDisabledDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query CodeRedemptions($batchId: String!, $page: Int, $perPage: Int) {\n    codeRedemptions(batchId: $batchId, page: $page, perPage: $perPage) {\n      total\n      items {\n        codeId\n        codeHint\n        account {\n          id\n          displayName\n          avatar\n        }\n        status\n        redeemedAt\n        completedAt\n        heldUntil\n      }\n    }\n  }\n"): typeof import('./graphql').CodeRedemptionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ShopCounts($items: Boolean!, $orders: Boolean!, $codes: Boolean!) {\n    shopItems(all: true) @include(if: $items) {\n      id\n    }\n    orders(page: 1, perPage: 1) @include(if: $orders) {\n      total\n    }\n    codeBatches(page: 1, perPage: 1) @include(if: $codes) {\n      total\n    }\n  }\n"): typeof import('./graphql').ShopCountsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SubscriptionFields on SubscriptionBilling {\n    available\n    state\n    paidUntil\n    renewsAt\n    canManage\n    trial\n  }\n"): typeof import('./graphql').SubscriptionFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SubscriptionPortal {\n    subscriptionPortal\n  }\n"): typeof import('./graphql').SubscriptionPortalDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountSubscriptionBilling($accountId: String!) {\n    accountSubscriptionBilling(accountId: $accountId) {\n      ...SubscriptionFields\n    }\n  }\n"): typeof import('./graphql').AccountSubscriptionBillingDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment AnnouncementFields on Announcement {\n    id\n    kind\n    text\n    linkUrl\n    linkLabel\n    badgeId\n    types\n    title\n    details\n    startsAt\n    endsAt\n    endedAt\n    createdAt\n    updatedAt\n    live\n    emote {\n      id\n      name\n      host\n      animated\n      files {\n        name\n        width\n        height\n        isStatic\n      }\n    }\n  }\n"): typeof import('./graphql').AnnouncementFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ActiveAnnouncement {\n    activeAnnouncement {\n      ...AnnouncementFields\n    }\n  }\n"): typeof import('./graphql').ActiveAnnouncementDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ActivePopups {\n    activePopups {\n      ...AnnouncementFields\n    }\n  }\n"): typeof import('./graphql').ActivePopupsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Announcements {\n    announcements {\n      ...AnnouncementFields\n    }\n  }\n"): typeof import('./graphql').AnnouncementsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateAnnouncement($input: AnnouncementInput!) {\n    createAnnouncement(input: $input) {\n      ...AnnouncementFields\n    }\n  }\n"): typeof import('./graphql').CreateAnnouncementDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateAnnouncement($id: String!, $input: AnnouncementInput!) {\n    updateAnnouncement(id: $id, input: $input) {\n      ...AnnouncementFields\n    }\n  }\n"): typeof import('./graphql').UpdateAnnouncementDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation EndAnnouncement($id: String!) {\n    endAnnouncement(id: $id) {\n      ...AnnouncementFields\n    }\n  }\n"): typeof import('./graphql').EndAnnouncementDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query NotificationPrefs {\n    myNotificationPrefs {\n      kind\n      notify\n      toast\n      required\n    }\n  }\n"): typeof import('./graphql').NotificationPrefsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetNotificationPrefs($prefs: [NotificationPrefInput!]!) {\n    setNotificationPrefs(prefs: $prefs) {\n      kind\n      notify\n      toast\n      required\n    }\n  }\n"): typeof import('./graphql').SetNotificationPrefsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SignInPlatforms {\n    signInPlatforms\n  }\n"): typeof import('./graphql').SignInPlatformsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SentMessageFields on SentStaffMessage {\n    id\n    tone\n    types\n    title\n    text\n    showSender\n    sentBy {\n      id\n      displayName\n      avatar\n    }\n    createdAt\n    withdrawnAt\n    recipientCount\n    seenCount\n  }\n"): typeof import('./graphql').SentMessageFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StaffMessages($before: String, $accountId: String) {\n    staffMessages(before: $before, accountId: $accountId) {\n      ...SentMessageFields\n    }\n  }\n"): typeof import('./graphql').StaffMessagesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StaffMessageRecipients($id: String!) {\n    staffMessageRecipients(id: $id) {\n      account {\n        id\n        displayName\n        avatar\n      }\n      seenAt\n    }\n  }\n"): typeof import('./graphql').StaffMessageRecipientsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SendStaffMessage($input: StaffMessageInput!) {\n    sendStaffMessage(input: $input) {\n      ...SentMessageFields\n    }\n  }\n"): typeof import('./graphql').SendStaffMessageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation WithdrawStaffMessage($id: String!) {\n    withdrawStaffMessage(id: $id)\n  }\n"): typeof import('./graphql').WithdrawStaffMessageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyStaffMessages {\n    myStaffMessages {\n      id\n      tone\n      title\n      text\n      senderName\n      open\n      createdAt\n    }\n  }\n"): typeof import('./graphql').MyStaffMessagesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CloseStaffMessage($id: String!, $place: AnnouncementType!) {\n    closeStaffMessage(id: $id, place: $place)\n  }\n"): typeof import('./graphql').CloseStaffMessageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PublicRestriction($accountId: String!) {\n    publicRestriction(accountId: $accountId) {\n      wholeAccount\n      temporary\n    }\n  }\n"): typeof import('./graphql').PublicRestrictionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyRestrictions {\n    myRestrictions {\n      kind\n      endsAt\n    }\n  }\n"): typeof import('./graphql').MyRestrictionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StaffNotes($accountId: String!) {\n    staffNotes(accountId: $accountId) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n"): typeof import('./graphql').StaffNotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddStaffNote($accountId: String!, $body: String!) {\n    addStaffNote(accountId: $accountId, body: $body) {\n      id\n      authorId\n      body\n      createdAt\n    }\n  }\n"): typeof import('./graphql').AddStaffNoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteStaffNote($id: String!) {\n    deleteStaffNote(id: $id)\n  }\n"): typeof import('./graphql').DeleteStaffNoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountSessions($accountId: String!) {\n    accountSessions(accountId: $accountId) {\n      id\n      kind\n      device\n      createdAt\n      lastSeenAt\n      expiresAt\n    }\n  }\n"): typeof import('./graphql').AccountSessionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SubscriptionPaymentFields on SubscriptionPayment {\n    provider\n    polarOrderId\n    polarSubscriptionId\n    amountCents\n    currency\n    billingReason\n    granted\n    status\n    paidAt\n    refundRequestedAt\n    refundedAt\n  }\n"): typeof import('./graphql').SubscriptionPaymentFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountSubscriptionPayments($accountId: String!) {\n    accountSubscriptionPayments(accountId: $accountId) {\n      ...SubscriptionPaymentFields\n    }\n  }\n"): typeof import('./graphql').AccountSubscriptionPaymentsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefundSubscriptionPayment($polarOrderId: String!, $reason: String!) {\n    refundSubscriptionPayment(polarOrderId: $polarOrderId, reason: $reason) {\n      ...SubscriptionPaymentFields\n    }\n  }\n"): typeof import('./graphql').RefundSubscriptionPaymentDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation GrantSubscription($accountId: String!, $days: Int!, $reason: String!) {\n    grantSubscription(accountId: $accountId, days: $days, reason: $reason) {\n      id\n      plan\n      state\n      startsAt\n      endsAt\n      source\n    }\n  }\n"): typeof import('./graphql').GrantSubscriptionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment StaffGiftFields on StaffGift {\n    id\n    provider\n    kind\n    anonymous\n    status\n    amountCents\n    currency\n    polarOrderId\n    checkoutId\n    createdAt\n    paidAt\n    refundRequestedAt\n    refundedAt\n    buyer {\n      ...GiftPartyFields\n    }\n    recipient {\n      ...GiftPartyFields\n    }\n  }\n"): typeof import('./graphql').StaffGiftFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountSubscriptionGifts($accountId: String!) {\n    accountSubscriptionGifts(accountId: $accountId) {\n      ...StaffGiftFields\n    }\n  }\n"): typeof import('./graphql').AccountSubscriptionGiftsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefundSubscriptionGift($giftId: String!, $reason: String!) {\n    refundSubscriptionGift(giftId: $giftId, reason: $reason) {\n      ...StaffGiftFields\n    }\n  }\n"): typeof import('./graphql').RefundSubscriptionGiftDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountSubscriptions($accountId: String!) {\n    accountSubscriptions(accountId: $accountId) {\n      id\n      plan\n      state\n      startsAt\n      endsAt\n      source\n    }\n  }\n"): typeof import('./graphql').AccountSubscriptionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment GrantFields on EntitlementGrant {\n    kind\n    itemId\n    itemName\n    accountId\n    source\n    reason\n    grantedBy\n    grantedAt\n    orderId\n    orderName\n    orderStatus\n    codeBatchId\n    codeBatchName\n    rewardId\n    rewardMonths\n    months\n    revokedAt\n    revokedBy\n    revokeReason\n    active\n  }\n"): typeof import('./graphql').GrantFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EntitlementGraph($accountId: String!) {\n    entitlementGraph(accountId: $accountId) {\n      ...GrantFields\n    }\n  }\n"): typeof import('./graphql').EntitlementGraphDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EntitlementHolders($kind: GrantKind!, $id: String!) {\n    entitlementHolders(kind: $kind, id: $id) {\n      ...GrantFields\n    }\n  }\n"): typeof import('./graphql').EntitlementHoldersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StandingSettings {\n    standingSettings {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n    standingSettingsDefaults {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n    }\n  }\n"): typeof import('./graphql').StandingSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query StandingRules {\n    standingSettings {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n    }\n  }\n"): typeof import('./graphql').StandingRulesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetStandingSettings($input: StandingSettingsInput!) {\n    setStandingSettings(input: $input) {\n      threshold\n      floor\n      decayFloor\n      deniedPenalty\n      removedPenalty\n      decayPoints\n      decayDays\n      step1Points\n      step1UpTo\n      step2Points\n      step2UpTo\n      step3Points\n      seasonalMinPoints\n      updatedAt\n      updatedBy {\n        id\n        displayName\n      }\n    }\n  }\n"): typeof import('./graphql').SetStandingSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment StatDayFields on StatDay {\n    day\n    accountsNew\n    accountsTotal\n    linksTwitch\n    linksKick\n    linksDiscord\n    identitiesTwitch\n    identitiesKick\n    identitiesDiscord\n    activeAccounts\n    visitors\n    emotesUploaded\n    emotesImported\n    emotesApproved\n    emotesRejected\n    emotesLive\n    setAdds\n    setRemoves\n    slotsTotal\n    channelAdds\n    channelRemoves\n    channelsNew\n    channelsTotal\n    setsNew\n    setsTotal\n    reportsNew\n  }\n"): typeof import('./graphql').StatDayFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SiteStats($days: Int) {\n    siteStats(days: $days) {\n      rangeDays\n      from\n      to\n      updatedAt\n      activeSince\n      visitorsSince\n      days {\n        ...StatDayFields\n      }\n      previousDays {\n        ...StatDayFields\n      }\n      topEmotes {\n        channels\n        sets\n        emote {\n          id\n          name\n          host\n          animated\n          files {\n            name\n            format\n            scale\n            width\n            height\n            size\n            isStatic\n          }\n        }\n      }\n      mostAdded {\n        channelsAdded\n        channelsRemoved\n        emote {\n          id\n          name\n          host\n          animated\n          files {\n            name\n            format\n            scale\n            width\n            height\n            size\n            isStatic\n          }\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').SiteStatsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SiteMoneyStats($days: Int) {\n    siteMoneyStats(days: $days) {\n      rangeDays\n      from\n      to\n      days {\n        day\n        orders\n        subscriptionPayments\n        subscribers\n        subsNew\n        subsRenewed\n        subsEnded\n        trialsStarted\n        trialsConverted\n        gifts\n        revenue {\n          currency\n          cents\n        }\n      }\n      previousDays {\n        day\n        orders\n        subscriptionPayments\n        subscribers\n        subsNew\n        subsRenewed\n        subsEnded\n        trialsStarted\n        trialsConverted\n        gifts\n        revenue {\n          currency\n          cents\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').SiteMoneyStatsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment InsightDayFields on InsightDay {\n    day\n    cohortSize\n    cohortLinked\n    cohortEmoted\n    cohortBack7\n    cohortBack30\n    queuePending\n    reviewMedianMinutes\n    reviewP90Minutes\n    uploadsFailed\n    apiKeys\n    apiKeysUsed\n    appSignIns\n    webhookDeliveries\n    webhookFailures\n    rateLimited\n    wsPeak\n    wsAverage\n    requests\n    serverErrors\n    latencyP95Ms\n    searches\n    searchesEmpty\n    channelsTwitch\n    channelsKick\n    activeChannelsTwitch\n    activeChannelsKick\n    channelsNewTwitch\n    channelsNewKick\n  }\n"): typeof import('./graphql').InsightDayFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SiteInsights($days: Int) {\n    siteInsights(days: $days) {\n      rangeDays\n      from\n      to\n      since\n      returnsSince\n      days {\n        ...InsightDayFields\n      }\n      previousDays {\n        ...InsightDayFields\n      }\n      zeroSearches {\n        query\n        count\n      }\n      badges {\n        id\n        name\n        shown\n        owned\n      }\n      paints {\n        id\n        name\n        shown\n        owned\n      }\n    }\n  }\n"): typeof import('./graphql').SiteInsightsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SubscriberRewardFields on SubscriberReward {\n    id\n    minMonths\n    note\n    state\n    launchAt\n    launchedAt\n    endsAt\n    holders\n    waiting\n    createdAt\n    updatedAt\n    items {\n      kind\n      id\n      name\n      hiddenInHub\n      badge {\n        ...BadgeFields\n      }\n      paint {\n        ...PaintFields\n      }\n    }\n  }\n"): typeof import('./graphql').SubscriberRewardFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SubscriberRewardRunFields on SubscriberRewardRun {\n    id\n    trigger\n    state\n    rewardId\n    requestedBy {\n      id\n      displayName\n    }\n    launched\n    given\n    accounts\n    error\n    createdAt\n    startedAt\n    finishedAt\n  }\n"): typeof import('./graphql').SubscriberRewardRunFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SubscriberRewards {\n    subscriberRewards {\n      rewards {\n        ...SubscriberRewardFields\n      }\n      subscribers\n      waiting\n      nextRunAt\n      openRun {\n        ...SubscriberRewardRunFields\n      }\n      runs {\n        ...SubscriberRewardRunFields\n      }\n    }\n  }\n"): typeof import('./graphql').SubscriberRewardsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SubscriberRewardPreview($minMonths: Int!, $items: [SubscriberRewardItemInput!]!) {\n    subscriberRewardPreview(minMonths: $minMonths, items: $items) {\n      accounts\n      cosmetics\n    }\n  }\n"): typeof import('./graphql').SubscriberRewardPreviewDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MySubscriberProgress {\n    mySubscriberProgress {\n      subscribed\n      months\n      steps\n      nextStep\n    }\n  }\n"): typeof import('./graphql').MySubscriberProgressDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateSubscriberReward($input: SubscriberRewardInput!) {\n    createSubscriberReward(input: $input) {\n      ...SubscriberRewardFields\n    }\n  }\n"): typeof import('./graphql').CreateSubscriberRewardDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSubscriberReward($id: String!, $input: SubscriberRewardInput!) {\n    updateSubscriberReward(id: $id, input: $input) {\n      ...SubscriberRewardFields\n    }\n  }\n"): typeof import('./graphql').UpdateSubscriberRewardDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteSubscriberReward($id: String!) {\n    deleteSubscriberReward(id: $id)\n  }\n"): typeof import('./graphql').DeleteSubscriberRewardDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation EndSubscriberReward($id: String!) {\n    endSubscriberReward(id: $id) {\n      ...SubscriberRewardFields\n    }\n  }\n"): typeof import('./graphql').EndSubscriberRewardDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetSubscriberRewardItemHidden($rewardId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $hidden: Boolean!) {\n    setSubscriberRewardItemHidden(rewardId: $rewardId, kind: $kind, cosmeticId: $cosmeticId, hidden: $hidden) {\n      ...SubscriberRewardFields\n    }\n  }\n"): typeof import('./graphql').SetSubscriberRewardItemHiddenDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PushSubscriberReward($id: String!) {\n    pushSubscriberReward(id: $id) {\n      ...SubscriberRewardRunFields\n    }\n  }\n"): typeof import('./graphql').PushSubscriberRewardDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RunSubscriberRewards {\n    runSubscriberRewards {\n      ...SubscriberRewardRunFields\n    }\n  }\n"): typeof import('./graphql').RunSubscriberRewardsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment HubBillingFields on SubscriptionBilling {\n    available\n    state\n    plan\n    nextPlan\n    nextPlanAt\n    paidUntil\n    renewsAt\n    chargeMovedFrom\n    chargeMovingTo\n    nextChargeCents\n    nextChargeCurrency\n    canManage\n    canMove\n    moved\n    trial\n    offers {\n      plan\n      priceCents\n      currency\n    }\n    giftOffers {\n      kind\n      months\n      days\n      priceCents\n      currency\n    }\n  }\n"): typeof import('./graphql').HubBillingFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment GiftPartyFields on GiftParty {\n    id\n    displayName\n    login\n    platform\n    avatar\n  }\n"): typeof import('./graphql').GiftPartyFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MySubscription {\n    mySubscription {\n      ...HubBillingFields\n    }\n  }\n"): typeof import('./graphql').MySubscriptionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartSubscriptionCheckout($plan: SubscriptionPlan!) {\n    startSubscriptionCheckout(plan: $plan) {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n"): typeof import('./graphql').StartSubscriptionCheckoutDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation MoveSubscription {\n    moveSubscription {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n"): typeof import('./graphql').MoveSubscriptionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CancelSubscription {\n    cancelSubscription {\n      ...HubBillingFields\n    }\n  }\n"): typeof import('./graphql').CancelSubscriptionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ResumeSubscription {\n    resumeSubscription {\n      ...HubBillingFields\n    }\n  }\n"): typeof import('./graphql').ResumeSubscriptionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ChangeSubscriptionPlan($plan: SubscriptionPlan!) {\n    changeSubscriptionPlan(plan: $plan) {\n      ...HubBillingFields\n    }\n  }\n"): typeof import('./graphql').ChangeSubscriptionPlanDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation KeepSubscriptionPlan {\n    keepSubscriptionPlan {\n      ...HubBillingFields\n    }\n  }\n"): typeof import('./graphql').KeepSubscriptionPlanDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment HubCosmeticFields on SubscriberRewardItem {\n    kind\n    id\n    name\n    badge {\n      ...BadgeFields\n    }\n    paint {\n      ...PaintFields\n    }\n  }\n"): typeof import('./graphql').HubCosmeticFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query HubProgress {\n    mySubscriberProgress {\n      subscribed\n      months\n      steps\n      nextStep\n      totalDays\n      currentCosmetics {\n        ...HubCosmeticFields\n      }\n      reachedStep\n      reachedCosmetics {\n        ...HubCosmeticFields\n      }\n      nextCosmetics {\n        ...HubCosmeticFields\n      }\n      nextStepAt\n      reachedPending\n      nextRunAt\n      changesInSeconds\n    }\n  }\n"): typeof import('./graphql').HubProgressDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyReceivedGifts($limit: Int) {\n    myReceivedGifts(limit: $limit) {\n      id\n      kind\n      anonymous\n      startsAt\n      endsAt\n      state\n      from {\n        ...GiftPartyFields\n      }\n    }\n  }\n"): typeof import('./graphql').MyReceivedGiftsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MySentGifts($limit: Int) {\n    mySentGifts(limit: $limit) {\n      id\n      kind\n      anonymous\n      status\n      createdAt\n      paidAt\n      checkoutId\n      recipient {\n        ...GiftPartyFields\n      }\n    }\n  }\n"): typeof import('./graphql').MySentGiftsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartGiftCheckout($recipientId: String!, $kind: GiftKind!, $anonymous: Boolean!, $recipientPlatform: Platform, $recipientLogin: String) {\n    startGiftCheckout(recipientId: $recipientId, kind: $kind, anonymous: $anonymous, recipientPlatform: $recipientPlatform, recipientLogin: $recipientLogin) {\n      transactionId\n      checkoutUrl\n      provider\n      giftId\n    }\n  }\n"): typeof import('./graphql').StartGiftCheckoutDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment PersonCountFields on PersonCount {\n    account {\n      id\n      displayName\n      avatar\n    }\n    identities {\n      platform\n      login\n      displayName\n    }\n    count\n  }\n"): typeof import('./graphql').PersonCountFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ActivityTopActors($accountId: String, $emoteId: String, $filter: ActivityFilter, $limit: Int) {\n    activityTopActors(accountId: $accountId, emoteId: $emoteId, filter: $filter, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n"): typeof import('./graphql').ActivityTopActorsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AuditTopPeople(\n    $by: AuditPersonRole\n    $targetKind: String\n    $targetId: String\n    $actorId: String\n    $action: String\n    $actions: [String!]\n    $since: String\n    $until: String\n    $limit: Int\n  ) {\n    auditTopPeople(\n      by: $by\n      targetKind: $targetKind\n      targetId: $targetId\n      actorId: $actorId\n      action: $action\n      actions: $actions\n      since: $since\n      until: $until\n      limit: $limit\n    ) {\n      ...PersonCountFields\n    }\n  }\n"): typeof import('./graphql').AuditTopPeopleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query OrderTopBuyers($status: OrderStatus, $itemId: String, $limit: Int) {\n    orderTopBuyers(status: $status, itemId: $itemId, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n"): typeof import('./graphql').OrderTopBuyersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ReviewTopUploaders($filter: ReviewQueueFilter, $limit: Int) {\n    reviewTopUploaders(filter: $filter, limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n"): typeof import('./graphql').ReviewTopUploadersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query EntitlementTopHolders($limit: Int) {\n    entitlementTopHolders(limit: $limit) {\n      ...PersonCountFields\n    }\n  }\n"): typeof import('./graphql').EntitlementTopHoldersDocument;


export function graphql(source: string) {
  return (documents as any)[source] ?? {};
}
