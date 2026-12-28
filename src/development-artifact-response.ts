// Shape validation is performed before this check. A well-formed reply to an
// approval/export must also describe the exact candidate and requested action.
type ArtifactView={status:string;run_id:string|null;workspace_path:string|null;
 baseline_checkpoint:string|null;candidate_checkpoint:string|null;diff:string|null;
 evidence:{diff_sha256:string}|null;approved:boolean;approval_sha256:string|null;export_path:string|null};

export function requireDevelopmentArtifactResponse<T extends ArtifactView>(before:ArtifactView,after:T,destination?:string):T{
 const sameCandidate=before.status==='COMPLETED'&&after.status==='COMPLETED'&&before.run_id!==null&&
  before.run_id===after.run_id&&before.workspace_path===after.workspace_path&&
  before.baseline_checkpoint===after.baseline_checkpoint&&before.candidate_checkpoint===after.candidate_checkpoint&&
  before.diff===after.diff&&before.evidence!==null&&after.evidence!==null&&before.evidence.diff_sha256===after.evidence.diff_sha256;
 const approvalMatches=after.approved&&after.approval_sha256!==null&&
  (!before.approved||before.approval_sha256===after.approval_sha256);
 const exportMatches=destination===undefined?before.export_path===after.export_path:
  before.approved&&destination.length>0&&after.export_path===destination;
 if(!sameCandidate||!approvalMatches||!exportMatches)
  throw new Error('Development artifact acknowledgement does not match the requested operation');
 return after;
}

// Native rollback retains the historical candidate/approval but restores only
// the run's workspace. A reply must prove the exact requested rollback state.
type RollbackView=ArtifactView&{rollback_available:boolean;evidence:{diff_sha256:string;rollback_verified:boolean}|null};
export function requireDevelopmentRollbackResponse<T extends RollbackView>(before:RollbackView,after:T):T{
 if(before.status!=='COMPLETED'||!before.rollback_available||!before.run_id||!before.workspace_path||
  after.status!=='ROLLED_BACK'||after.rollback_available!==false||before.run_id!==after.run_id||
  before.workspace_path!==after.workspace_path||before.baseline_checkpoint!==after.baseline_checkpoint||
  before.candidate_checkpoint!==after.candidate_checkpoint||before.diff!==after.diff||
  !before.evidence||!after.evidence||before.evidence.diff_sha256!==after.evidence.diff_sha256||
  after.evidence.rollback_verified!==true||before.approved!==after.approved||
  before.approval_sha256!==after.approval_sha256||before.export_path!==after.export_path)
  throw new Error('Development rollback acknowledgement does not match the requested operation');
 return after;
}

// Pause and resume acknowledge a request, not a completed transition. In
// particular native resume remains PAUSED until workspace revalidation finishes.
type RunControlView={run_id:string|null;status:string;phase:string;error:string|null};
export function requireDevelopmentRunControlResponse<T extends RunControlView>(before:RunControlView,after:T,action:'pause'|'resume'):T{
 const status=action==='pause'?'PAUSING':'PAUSED';
 const phase=action==='pause'?'Pause requested; finishing the current bounded operation':'Resume requested; workspace evidence is being revalidated';
 if(!before.run_id||after.run_id!==before.run_id||after.status!==status||after.phase!==phase||after.error!==null)
  throw new Error('Development run control acknowledgement does not match the requested operation');
 return after;
}
