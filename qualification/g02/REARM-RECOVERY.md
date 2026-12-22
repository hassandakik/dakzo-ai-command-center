# Restart approval recovery in the offline model

This fixture never releases the stop or dispatches work. Its 30-tick lifetime limit is synthetic. It supplies no Windows qualification or authority to restart.

- DENIED means this attempt did not commit. An earlier attempt may already have spent the approval. Never use this result as evidence that a retry is safe.
- SPENT_NOT_RESTARTED means the transaction committed. Even if the final check fails, the approval is spent. Preserve the record and keep dispatch disabled.
- After a crash, storage error or missing receipt, treat the outcome as unknown. Keep the stop latched. Preserve the journal and associated evidence for reconciliation.

Before considering a future recovery, compare the durable spent record, deployment, generation, nonce and stop history with independently retained evidence. Any uncertainty blocks recovery. Never delete a record, retry a spent approval, substitute another nonce for the same generation or advance the generation by hand. A new generation requires a separately qualified protected recovery process and fresh owner authorization. This model provides no such process.
