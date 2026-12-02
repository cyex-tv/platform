// Built once: the page reads nothing about the visitor on the server (the session is the browser's
// alone), so every request gets the same file. The announcement bar asks from the browser here,
// as on the other prerendered pages, and app.html's hint holds its place.
export const prerender = true;
