// The reader's time zone, named the same way wherever admin pages take or show a time.

/** The browser's time zone (`Europe/Zurich`), or `local time` when it can't be read. */
export function zoneName(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'local time';
  } catch {
    return 'local time';
  }
}

/** `Europe/Zurich time`; `your local time` when the zone has no name. */
export function zoneLabel(): string {
  const z = zoneName();
  return z === 'local time' ? 'your local time' : `${z} time`;
}
