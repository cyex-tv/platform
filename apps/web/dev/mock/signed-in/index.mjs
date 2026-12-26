// Mock API: signed in/index. See ../mock-api.mjs.
import { signedInAccount } from './account.mjs';
import { signedInEmotes } from './emotes.mjs';
import { signedInSets } from './sets.mjs';
import { signedInChannels } from './channels.mjs';
import { signedInEditors } from './editors.mjs';
import { signedInReview } from './review.mjs';
import { signedInAdmin } from './admin.mjs';
import { signedInRoles } from './roles.mjs';
import { signedInDevelopers } from './developers.mjs';
import { signedInIssuedTokens } from './issued-tokens.mjs';
import { signedInImports } from './imports.mjs';
import { signedInPlanner } from '../planner.mjs';
import { signedInGlobalSets } from '../global-sets.mjs';
import { signedInAdminEvents } from '../admin-events.mjs';
import { showMine, signedInAvatars } from '../avatars.mjs';
import { signedInOfflineScreens } from '../offline-screens.mjs';
import { REPORTS } from '../review.mjs';
import { signedInSubscriberRewards } from '../subscriber-rewards.mjs';
import { signedInCampaigns } from '../campaigns.mjs';
import { signedInBugs } from '../bugs.mjs';
import { signedInDeveloperApps } from '../developer-apps.mjs';
import { signedInSeasonal } from './seasonal.mjs';
import { signedInDeck } from '../deck.mjs';
import { signedInSetThemes } from '../set-themes.mjs';
import { SETS } from '../set-data.mjs';
import { ME_SUMMARY } from '../config.mjs';

const setThemes = (op, body, v, ADMIN) => signedInSetThemes(op, body, v, ADMIN, SETS);
const offlineScreens = (op, body, v, ADMIN) => signedInOfflineScreens(op, body, v, ADMIN, REPORTS);

export function signedIn(body, v, ADMIN) {
  const op = (body.query.match(/(?:query|mutation)\s+(\w+)/) ?? [])[1];
  for (const area of [signedInPlanner, signedInAvatars, offlineScreens, signedInGlobalSets, signedInAccount, signedInEmotes, signedInSets, setThemes, signedInChannels, signedInEditors, signedInReview, signedInAdmin, signedInRoles, signedInDevelopers, signedInIssuedTokens, signedInImports, signedInAdminEvents, signedInSubscriberRewards, signedInCampaigns, signedInBugs, signedInDeveloperApps, signedInSeasonal, signedInDeck]) {
    const out = area(op, body, v, ADMIN);
    if (out !== null && out !== undefined) {
      // The picture you show (ADR 0051): your custom one while you subscribe, else your connection's.
      if (op === 'Me' && out.data?.me) {
        showMine();
        out.data.me.avatar = ME_SUMMARY.avatar;
      }
      return out;
    }
  }
  return null;
}
