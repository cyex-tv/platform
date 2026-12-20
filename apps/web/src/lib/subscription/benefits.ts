// What a subscription gives, named the same way everywhere (the subscription page's "What you get",
// the shop's banner): one feature box each, with where it is used. More room for emotes is both the
// bigger personal set (ADR 0038) and the channel slots subscribed time unlocks (ADR 0057).
export type Benefit = { key: 'emotes' | 'picture' | 'badge' | 'paint'; title: string; text: string; icon: 'layers' | 'circle-user' | 'badge' | 'brush' };

export const BENEFITS: Benefit[] = [
  { key: 'emotes', title: 'More room for emotes', text: 'A bigger personal set, and 50 more emote slots for your channel every month you subscribe.', icon: 'layers' },
  { key: 'picture', title: 'Animated profile pictures', text: 'Upload a picture that moves, and switch back any time.', icon: 'circle-user' },
  { key: 'badge', title: 'Subscriber badges', text: 'A badge next to your name that changes as your months add up.', icon: 'badge' },
  { key: 'paint', title: 'Subscriber name paints', text: 'Paints for your name in chat, with more unlocking over time.', icon: 'brush' },
];
