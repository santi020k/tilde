// Serves the installer at the root of the repository, so `curl -fsSL https://tilde.santi020k.com/install.sh | sh`
// runs the same script as the release that it installs. public/_headers serves it as plain text.
import type { APIRoute } from "astro";
import script from "../../../install.sh?raw";

export const GET: APIRoute = () => new Response(script);
