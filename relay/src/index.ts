import { CloudBoard } from "./cloud_board.js";
import { PushAuthCache } from "./push_auth_cache.js";
import { RelayRoom } from "./relay_room.js";
import { handleWorkerRequest, IsolateAuthCache } from "./router.js";
import type { Env } from "./types.js";

export { CloudBoard, PushAuthCache, RelayRoom };

const isolateAuthCache = new IsolateAuthCache();

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const response = await handleWorkerRequest(request, env, isolateAuthCache);
    if (response.status === 101) {
      return response;
    }
    const headers = new Headers(response.headers);
    headers.set("X-Robots-Tag", "noindex, nofollow");
    return new Response(response.body, {
      status: response.status,
      statusText: response.statusText,
      headers,
    });
  },
};
