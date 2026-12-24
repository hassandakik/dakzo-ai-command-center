import test from 'node:test';
import assert from 'node:assert/strict';
import { lockedResponse } from './locked-handler.mjs';

test('pre-review handler denies all traffic without inspecting bindings or request bodies', async () => {
  const unavailable = new Proxy({}, { get() { throw Error('unexpected account/storage access'); } });
  const response = lockedResponse(unavailable, unavailable);
  assert.equal(response.status, 503);
  assert.equal(response.headers.get('cache-control'), 'no-store');
  assert.deepEqual(await response.json(), { status: 'REVIEW_AND_DEPLOYMENT_AUTHORIZATION_REQUIRED', authorizes_execution: false });
});
