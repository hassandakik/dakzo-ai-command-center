// Deployment preparation ONLY. Not a materialized F04/F05 witness prototype.
// Removing this lock and wiring ledger/transport requires reviewed scope/build
// permissions and a new exact-artifact deployment/run approval. Never deploy now.
import { DurableObject } from 'cloudflare:workers';
import { lockedResponse } from './locked-handler.mjs';

export class Witness extends DurableObject {
  async fetch() { return lockedResponse(); }
}
export default { async fetch() { return lockedResponse(); } };
