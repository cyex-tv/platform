// The pictures in the help articles: real pages, taken by dev/e2e/help-pictures.mjs (its shots are in
// dev/e2e/help-shots.mjs) into static/help as <name>-dark.webp and <name>-light.webp. Take one again
// when its page changes.
import sizes from './picture-sizes.json';

export interface Picture {
  name: string;
  alt: string;
  /** In CSS px; the file has twice that. */
  width: number;
  height: number;
}

const ALT = {
  'sign-in': 'The sign-in page with buttons for Twitch, Kick and Discord.',
  'add-to-set': 'The Emotes page: your sets on the left, emotes with a + button in the middle, and what is in the set on the right.',
  'active-set': 'Active sets on the Channel dashboard, with the set Main picked for all platforms.',
  'channel-settings': 'Channel settings with the active set, the Personal emotes switch and the Emote modifiers choice.',
  schedules: 'The Add schedule window with a set, days, and a start and end time.',
  upload: 'The upload window with a picked emote, its name and tags on the left and its sizes on the right.',
  import: 'The import window with emotes found on 7TV, BTTV and FFZ, each with a checkbox.',
  'pending-emotes': 'Uploaded emotes on a profile, two of them marked Pending and one Rejected.',
  standing: 'Upload standing with the points, the streak, the next decay and a chart of the points over time.',
  sets: 'The sets of an account as cards, each with its first emotes and how full it is.',
  'rename-in-set': 'The names of one emote in a set, with a field to add another name.',
  themes: 'The Themes view of a set with a Christmas theme that changes two emotes.',
  'set-history': 'The Activity view of a set, with a snapshot picked and the Restore button.',
  'check-names': 'Name clashes on a set’s page, listing the names other platforms use too.',
  editors: 'Your editors in the settings, with cyexbot’s permissions and a field to add an editor.',
  'editor-permissions': 'The permissions window for the editor cyexbot, with a checkbox for each permission.',
  'editing-for': 'The accounts you edit for, with buttons for their sets, channels and emotes.',
  'name-font': 'The Name font list, showing the name seryxx in each font.',
  badge: 'The Badge list with the badges the account owns.',
  redeem: 'A code typed into the Redeem page, ready to redeem.',
  'manage-subscription': 'Subscription in the billing settings, with Cancel subscription and Manage payment and invoices.',
  'profile-picture': 'The Profile picture settings with the current picture and the Upload picture button.',
  connections: 'Connections in the account settings, with Twitch, Kick and Discord linked.',
  'sign-out': 'The Sign out everywhere button in the account settings.',
  'delete-account': 'The Delete account button in the account settings, with what happens to the account.',
  'hide-emote': 'The More menu of an emote, with Hide for me, Hide everything by its creator, and Report.',
  notifications: 'The notification settings with a Notify and a Pop up switch for each kind.',
  'pause-animations': 'Reduced motion and Pause animated emotes in the appearance settings.',
  'report-bug': 'The Report a bug window with a summary filled in.',
  'report-emote': 'The report form on an emote’s page, with a field for what is wrong.',
} satisfies Record<keyof typeof sizes, string>;

type Name = keyof typeof ALT;

const OF: Record<string, Name[]> = {
  'first-steps': ['add-to-set', 'active-set'],
  'how-do-i-sign-in': ['sign-in'],
  'what-files': ['upload'],
  'import-emotes': ['import'],
  'why-pending': ['pending-emotes'],
  'instant-approval': ['standing'],
  'what-is-a-set': ['sets'],
  'personal-set': ['sets'],
  'use-in-channel': ['active-set'],
  'set-alias': ['rename-in-set'],
  'no-personal-emotes': ['channel-settings'],
  'set-schedule': ['schedules'],
  'seasonal-themes': ['themes'],
  'set-history': ['set-history'],
  'check-names': ['check-names'],
  'modifiers-in-my-channel': ['channel-settings'],
  'what-are-editors': ['editors'],
  'editor-permissions': ['editor-permissions'],
  'editor-of-someone': ['editing-for'],
  'get-cosmetics': ['badge'],
  'name-fonts': ['name-font'],
  'redeem-a-code': ['redeem'],
  'manage-subscription': ['manage-subscription'],
  'profile-picture': ['profile-picture'],
  'link-accounts': ['connections'],
  'hide-emotes': ['hide-emote'],
  notifications: ['notifications'],
  'stop-animations': ['pause-animations'],
  'sign-out-everywhere': ['sign-out'],
  'delete-account': ['delete-account'],
  'report-a-bug': ['report-bug'],
  'report-emote': ['report-emote'],
};

/** The articles with pictures. */
export const PICTURED = Object.keys(OF);

export const picturesOf = (id: string): Picture[] =>
  (OF[id] ?? []).map((name) => ({ name, alt: ALT[name], width: sizes[name][0], height: sizes[name][1] }));
