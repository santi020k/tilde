// Serves the PowerShell installer at the root of the repository, for
// `irm https://tilde.santi020k.com/install.ps1 | iex`. public/_headers serves it as plain text, which
// PowerShell needs to run it.
import type { APIRoute } from "astro";
import script from "../../../install.ps1?raw";

export const GET: APIRoute = () => new Response(script);
