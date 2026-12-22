// The /developers groups. Every group is always shown open, as in the cyex logs docs; this only
// names them.

/** The id of the REST group for an OpenAPI tag. */
export const restGroupId = (tag: string): string => `rest-${tag.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')}`;
