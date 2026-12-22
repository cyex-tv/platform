// Admin pages end without the site footer: only staff see them, and the rail already holds
// every link they need (the root layout reads `footer`). They have no link preview either
// (`meta: null`, as on the redeem page): an admin link pasted in Discord or a chat stays a
// plain link, with no cyex.tv card under it.
export const load = () => ({ footer: 'none' as const, meta: null });
