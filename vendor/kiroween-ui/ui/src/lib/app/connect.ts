/** One session per page load, shared by every surface (moving between /chat, /models and /grpc
 * keeps it). The page is served by the container's door, so the door is this page's own origin;
 * the host handles identity and nothing here mints or sends one. */
import { writable } from 'svelte/store';
import type { Spec } from '@json-render/svelte';
import { createDoor } from '../door/client';
import { Session } from './session';
import type { StateTree } from '../chat/state-stream';
import { builtInSkeleton, builtInSurfaces, skeletonFrom, surfacesFrom, type Skeleton, type Surface } from '../shell/skeleton';

let connecting: Promise<Session> | null = null;

/** The connected session, for every surface; null until (or unless) it connects. */
export const session = writable<Session | null>(null);
/** The chatbot's latest view: the chatbot surface draws it as its own background. */
export const chatbotView = writable<Spec | null>(null);
/** The live state the chatbot's view binds to, folded from the chat's data-state chunks only. */
export const chatbotState = writable<StateTree>({});
let sealed: Promise<{ skeleton: Skeleton; surfaces: Surface[] }> | null = null;

export function connect(): Promise<Session> {
  if (!connecting) {
    connecting = (async () => {
      const { door, subscribe } = createDoor({ baseUrl: window.location.origin });
      const s = new Session(door, subscribe);
      // Components are read first; schema and state arrive in the feed.
      await s.loadComponents();
      void s.run();
      session.set(s);
      return s;
    })();
    connecting.catch(() => {
      connecting = null;
    });
  }
  return connecting;
}

/** The sealed skeleton and surface list; the built-in copies until (or unless) they arrive. */
export function sealedSurfaces(s: Session): Promise<{ skeleton: Skeleton; surfaces: Surface[] }> {
  if (!sealed) {
    sealed = s.listUiSurfaces().then(
      (list) => ({ skeleton: skeletonFrom(list) ?? builtInSkeleton, surfaces: surfacesFrom(list) ?? builtInSurfaces }),
      () => ({ skeleton: builtInSkeleton, surfaces: builtInSurfaces })
    );
  }
  return sealed;
}
