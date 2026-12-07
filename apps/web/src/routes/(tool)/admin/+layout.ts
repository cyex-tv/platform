// Admin pages end without the site footer: only staff see them, and the rail already holds
// every link they need (the root layout reads `footer`).
export const load = () => ({ footer: 'none' as const });
