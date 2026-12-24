import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash, generateKeyPairSync, sign } from 'node:crypto';
import { canonical } from '../g02/authority.mjs';
import { verifyCheckpoint } from './ledger.mjs';

// Inert synthetic keys only. The reserved genesis hash is not a real record.
const zero = '0'.repeat(64), h = 'a'.repeat(64);
const owner = generateKeyPairSync('ed25519'), reviewer = generateKeyPairSync('ed25519'), witness = generateKeyPairSync('ed25519');
const pem = pair => pair.publicKey.export({ type:'spki', format:'pem' });
const config = { deployment:'synthetic-deployment', epoch:1, key_epoch:1, graph_sha256:h, policy_sha256:h,
  max_records:2, owner:{id:'owner',key:pem(owner)}, reviewer:{id:'reviewer',key:pem(reviewer)} };
const config_hash = createHash('sha256').update(canonical({config, receipt_key:witness.publicKey.export({type:'spki',format:'der'}).toString('base64')})).digest('hex');
const challenge = 'checkpoint-genesis-boundary';
function verifyTip(anchorSequence, anchorHash, sequence, record_hash) {
  const anchor = {deployment:config.deployment,epoch:config.epoch,sequence:anchorSequence,record_hash:anchorHash};
  const body = {version:1,deployment:config.deployment,epoch:config.epoch,key_epoch:config.key_epoch,config_hash,
    challenge,anchor_sequence:anchorSequence,anchor_hash:anchorHash,sequence,record_hash,authorizes_execution:false};
  const signature = sign(null,Buffer.concat([Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/CHECKPOINT/v1\0'),canonical(body)]),witness.privateKey).toString('base64');
  return verifyCheckpoint({body,signature},challenge,anchor,config,pem(witness));
}
test('a signed positive-height tip cannot carry the reserved zero genesis hash',()=>{
  assert.throws(()=>verifyTip(0,zero,1,zero),/checkpoint/);
});
test('a retained positive-height anchor cannot carry the reserved zero genesis hash',()=>{
  assert.throws(()=>verifyTip(1,zero,2,h),/anchor scope/);
});
test('a legitimate genesis and nonzero positive-height tip remain valid',()=>{
  assert.equal(verifyTip(0,zero,0,zero).sequence,0);
  assert.equal(verifyTip(0,zero,2,h).record_hash,h);
  assert.equal(verifyTip(1,h,1,h).sequence,1);
});
test('reject nonzero genesis, rollback and record-budget overflow',()=>{
  assert.throws(()=>verifyTip(0,h,1,h),/anchor scope/);
  assert.throws(()=>verifyTip(1,h,0,zero),/checkpoint/);
  assert.throws(()=>verifyTip(0,zero,3,h),/checkpoint/);
});
