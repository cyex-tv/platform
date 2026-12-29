// Mock API: whose login it is. On its own, without imports: the people's data and the checkouts that
// ask import each other's neighbours, and people.mjs registers itself here once it is loaded.
let people = () => [];
export const registerPeople = (find) => {
  people = find;
};
/** Whether `id` still has the login a page showed, as the API checks it: only when both are sent. */
export const hasLogin = (id, platform, login) => {
  if (!platform || !login) return true;
  const who = people().find((h) => h.account.id === id);
  return !who || who.identities.some((i) => i.platform === platform && i.login.toLowerCase() === String(login).trim().toLowerCase());
};
