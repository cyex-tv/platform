// What the account hub's error codes say to a person.
import { ApiError } from '$lib/api';

const DELETE: Record<string, string> = {
  confirm_mismatch: 'That doesn’t match any of your logins. Enter your Twitch or Kick login exactly.',
  website_only: 'Delete your account from the website, not from the app.',
  owner_protected: 'This account is protected as an owner account and can’t be deleted.',
  restricted: 'This account is restricted and can’t be deleted right now. Contact support for help.',
  rate_limited: 'Too many attempts. Wait a moment and try again.',
  signed_out: 'You’re already signed out.',
};

export function deleteMessage(err: unknown): string {
  if (err instanceof ApiError) return DELETE[err.code] ?? err.message;
  return 'Something went wrong. Nothing was deleted.';
}

export function exportMessage(err: unknown): string {
  if (err instanceof ApiError) {
    if (err.code === 'rate_limited') return 'You’ve reached the export limit for now. Try again in about an hour.';
    return err.message;
  }
  return 'Couldn’t export your data. Try again in a moment.';
}

const UNLINK: Record<string, string> = {
  restricted: 'Your account is restricted, so you can’t disconnect a platform right now.',
  last_identity: 'This is your only connected platform. Connect another platform before disconnecting this one.',
  not_found: 'That platform isn’t connected anymore.',
  rate_limited: 'Too many attempts. Wait a moment and try again.',
};

/** The sentence for a failed unlink of a linked Twitch or Kick sign-in. */
export function unlinkMessage(err: unknown): string {
  if (err instanceof ApiError) return UNLINK[err.code] ?? err.message;
  return 'Something went wrong. Nothing was disconnected.';
}
