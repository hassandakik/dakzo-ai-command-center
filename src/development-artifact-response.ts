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
