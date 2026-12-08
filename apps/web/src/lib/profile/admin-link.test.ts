import { describe, expect, it } from 'vitest';
import { adminUserHref, canOpenInAdmin } from './admin-link';

describe('Open in admin', () => {
  it('shows for the permissions the admin user page needs, to nobody else', () => {
    expect(canOpenInAdmin(null)).toBe(false);
    expect(canOpenInAdmin({ permissions: [] })).toBe(false);
    expect(canOpenInAdmin({ permissions: ['emotes.review', 'cosmetics.grant', 'audit.view'] })).toBe(false);
    for (const p of ['users.view', 'users.restrict', 'users.restrict_uploads', 'users.restrict_tickets', 'users.restrict_bug_reports', 'users.block']) {
      expect(canOpenInAdmin({ permissions: ['x', p] })).toBe(true);
    }
  });

  it('links to the admin page of that account', () => {
    expect(adminUserHref('01ABC')).toBe('/admin/users/01ABC');
    expect(adminUserHref('a/b')).toBe('/admin/users/a%2Fb');
  });

});
