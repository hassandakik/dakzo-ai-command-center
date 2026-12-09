// No environment variable or caller input can unlock this review-stage entry.
export function lockedResponse() {
  return new Response(JSON.stringify({ status: 'REVIEW_AND_DEPLOYMENT_AUTHORIZATION_REQUIRED', authorizes_execution: false }),
    { status: 503, headers: { 'content-type': 'application/json', 'cache-control': 'no-store' } });
}
