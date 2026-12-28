// What a subscription gives, named the same way everywhere (the subscription page's "What you get",
// the shop's banner): one feature box each, with where it is used. More room for emotes is both the
// bigger personal set (ADR 0038) and the channel slots subscribed time unlocks (ADR 0057).
import { count } from '$lib/format';
import type { SlotRules } from '$lib/sets/slots';

export type Benefit = { key: 'emotes' | 'picture' | 'badge' | 'paint'; title: string; text: string; /** The few words under the title on the shop's banner. */ short: string; icon: 'layers' | 'circle-user' | 'badge' | 'brush' };

/** The four, with the live emote slot numbers (ADR 0103). */
export const benefits = (slots: SlotRules): Benefit[] => [
  { key: 'emotes', title: 'More room for emotes', text: `A bigger personal set, and ${count(slots.step)} more emote slots for your channel every month you subscribe.`, short: `${count(slots.step)} more slots every month`, icon: 'layers' },
  { key: 'picture', title: 'Animated profile pictures', text: 'Upload a picture that moves, and switch back any time.', short: 'Switch back any time', icon: 'circle-user' },
  { key: 'badge', title: 'Subscriber badges', text: 'A badge next to your name that changes as your months add up.', short: 'Changes with your months', icon: 'badge' },
  { key: 'paint', title: 'Subscriber name paints', text: 'Paints for your name in chat, with more unlocking over time.', short: 'More unlock over time', icon: 'brush' },
];
