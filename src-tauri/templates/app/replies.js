// How an action ends: done with a result, or refused with the reason.
export const done = (result = 'Done.') => ({ok: true, status: 200, body: {result}});
export const refuse = reason => ({ok: false, status: 409, body: {error: String(reason)}});
