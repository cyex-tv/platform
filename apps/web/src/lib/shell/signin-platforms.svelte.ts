// Which platforms sign-in is set up for on this server (`signInPlatforms`). Twitch and Kick always
// show, as they always did; Discord is optional and shows only once the API says it is set up, so
// until the answer arrives (and when it fails) there is no Discord button. Browser only.
import { gqlPublic } from '$lib/api';
import { SIGN_IN_PLATFORMS } from '$lib/queries';

class SignInPlatforms {
  /** Platform ids as the API names them (`TWITCH`, `KICK`, `DISCORD`); null until known. */
  list = $state<string[] | null>(null);
  #asked = false;

  /** Asks once; a failed answer leaves the optional connections out. */
  load() {
    if (this.#asked) return;
    this.#asked = true;
    gqlPublic(SIGN_IN_PLATFORMS, {})
      .then((r) => (this.list = r.signInPlatforms))
      .catch(() => (this.#asked = false));
  }

  /** Back to not knowing (a new page load; the tests). */
  forget() {
    this.list = null;
    this.#asked = false;
  }

  get discord() {
    return this.list?.includes('DISCORD') ?? false;
  }
}

export const signInPlatforms = new SignInPlatforms();
